//! APKAward crawler & download resolver for https://apkaward.com
//! Provides category browsing (/new, /psp, /tool, /popular), sitemap-backed search,
//! app detail parsing, and direct APK/XAPK download link resolution.
#![allow(dead_code)]

use crate::crawler::{
    decode_html_entities, extract_attr, extract_between, html_to_paragraphs, parse_size_str,
    parse_size_to_bytes, AppDetail, AppItem, DownloadOption,
};
use crate::net;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

const BASE_URL: &str = "https://apkaward.com";
const SITEMAP_CACHE_PATH: &str = "/tmp/apkaward_urls.txt";

static SITEMAP_CACHE: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn cache_mutex() -> &'static Mutex<Vec<String>> {
    SITEMAP_CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

/// Fetch catalog items for a category tab
pub fn fetch_catalog(category_key: &str, page: usize) -> Result<Vec<AppItem>, String> {
    // /psp and /popular are single-page listings on APKAward
    if page > 1 && matches!(category_key, "ports" | "emulator" | "top" | "popular") {
        return Ok(Vec::new());
    }

    let path = match category_key {
        "ports" | "emulator" => "/psp",
        "apps" | "tools" => "/tool",
        "top" | "popular" => "/popular",
        _ => "/new",
    };

    let url = if page <= 1 {
        format!("{}{}", BASE_URL, path)
    } else {
        format!("{}{}/page/{}", BASE_URL, path, page)
    };

    let html = net::fetch_html(&url)?;
    Ok(parse_catalog(&html))
}

/// Parse category/listing HTML into AppItem list
pub fn parse_catalog(html: &str) -> Vec<AppItem> {
    let mut items = Vec::new();
    let mut seen_urls = HashSet::new();
    let mut pos = 0;

    while let Some(art_start) = html[pos..].find("<article") {
        let abs_start = pos + art_start;
        let rest = &html[abs_start..];
        let art_end = match rest.find("</article>") {
            Some(e) => e + "</article>".len(),
            None => break,
        };
        let card = &rest[..art_end];
        pos = abs_start + art_end;

        // Only process actual app cards (skip 404/empty wrapper articles)
        if !card.contains("apkbox") || !card.contains("class=\"pic\"") {
            continue;
        }

        let url = match extract_between(card, "<a href=\"", "\"") {
            Some(u) if u.starts_with("http") => u.to_string(),
            Some(u) if u.starts_with('/') => format!("{}{}", BASE_URL, u),
            _ => continue,
        };

        if seen_urls.contains(&url) {
            continue;
        }
        seen_urls.insert(url.clone());

        let icon_url = extract_between(card, "class=\"pic\"", "</a>")
            .and_then(|pic| extract_between(pic, "<img", ">"))
            .and_then(|img| extract_attr(img, "src"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let title_raw = extract_between(card, "<strong>", "</a>")
            .and_then(|s| s.rfind('>').map(|i| &s[i + 1..]))
            .or_else(|| {
                extract_between(card, "class=\"pic\"", ">")
                    .and_then(|a| extract_attr(a, "title"))
            })
            .unwrap_or("");
        let mut title = decode_html_entities(title_raw).trim().to_string();
        if title.ends_with(" APK") {
            title = title[..title.len() - 4].trim().to_string();
        }
        if title.is_empty() {
            continue;
        }

        let emo_raw = extract_between(card, "<i class=\"emo", "</i>")
            .and_then(|s| s.find('>').map(|i| &s[i + 1..]))
            .unwrap_or("");
        let emo = decode_html_entities(emo_raw).trim().to_string();

        let (version, edition) = split_emo(&emo);

        let id = url
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();

        items.push(AppItem {
            id,
            title,
            version,
            edition,
            url,
            icon_url,
        });
    }

    items
}

fn split_emo(emo: &str) -> (String, String) {
    if emo.is_empty() {
        return (String::new(), "APKAward".to_string());
    }
    if let Some((ver, mod_info)) = emo.split_once('+') {
        let ver = ver.trim().to_string();
        let mod_info = mod_info.trim().to_string();
        let edition = if mod_info.is_empty() {
            "APKAward".to_string()
        } else {
            mod_info
        };
        (ver, edition)
    } else {
        (emo.to_string(), "APKAward".to_string())
    }
}

/// Pre-warm the APKAward sitemap URL index in background
pub fn warm_cache() {
    let _ = get_or_build_url_index();
}

/// Build or load cached list of APKAward post URLs from sitemaps
fn get_or_build_url_index() -> Result<Vec<String>, String> {
    {
        let guard = cache_mutex().lock().unwrap_or_else(|e| e.into_inner());
        if !guard.is_empty() {
            return Ok(guard.clone());
        }
    }

    // Check /tmp cache (valid for 24 hours)
    if let Ok(meta) = std::fs::metadata(SITEMAP_CACHE_PATH) {
        if let Ok(modified) = meta.modified() {
            if modified.elapsed().unwrap_or_default().as_secs() < 86400 {
                if let Ok(content) = std::fs::read_to_string(SITEMAP_CACHE_PATH) {
                    let cached: Vec<String> = content
                        .lines()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !cached.is_empty() {
                        let mut guard = cache_mutex().lock().unwrap_or_else(|e| e.into_inner());
                        *guard = cached.clone();
                        return Ok(cached);
                    }
                }
            }
        }
    }

    let index_xml = net::fetch_html(&format!("{}/sitemap.xml", BASE_URL))?;
    let mut sub_sitemaps = Vec::new();
    let mut pos = 0;
    while let Some(loc) = extract_between(&index_xml[pos..], "<loc>", "</loc>") {
        let abs = pos + index_xml[pos..].find("<loc>").unwrap_or(0) + "<loc>".len() + loc.len();
        if loc.contains("sitemap-pt-post-") {
            sub_sitemaps.push(loc.trim().to_string());
        }
        pos = abs;
    }

    // Fetch all monthly post sitemaps in parallel (16 threads) and cache to /tmp
    let mut all_urls = Vec::new();
    let chunk_size = 16;
    for chunk in sub_sitemaps.chunks(chunk_size) {
        let mut handles = Vec::new();
        for sm_url in chunk {
            let u = sm_url.clone();
            handles.push(std::thread::spawn(move || {
                let mut urls = Vec::new();
                if let Ok(xml) = net::fetch_html(&u) {
                    let mut p = 0;
                    while let Some(loc) = extract_between(&xml[p..], "<loc>", "</loc>") {
                        let start = xml[p..].find("<loc>").unwrap_or(0) + "<loc>".len();
                        p += start + loc.len();
                        let u_clean = loc.trim();
                        if u_clean.starts_with(BASE_URL) {
                            urls.push(u_clean.to_string());
                        }
                    }
                }
                urls
            }));
        }
        for h in handles {
            if let Ok(urls) = h.join() {
                all_urls.extend(urls);
            }
        }
    }

    if !all_urls.is_empty() {
        let _ = std::fs::write(SITEMAP_CACHE_PATH, all_urls.join("\n"));
        let mut guard = cache_mutex().lock().unwrap_or_else(|e| e.into_inner());
        *guard = all_urls.clone();
    }

    Ok(all_urls)
}

/// Search APKAward using direct slug probe + cached sitemap URL matching
pub fn search_apps(query: &str, page: usize) -> Result<Vec<AppItem>, String> {
    let q_clean = query.trim().to_lowercase();
    if q_clean.is_empty() {
        return Ok(Vec::new());
    }

    let words: Vec<&str> = q_clean
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return Ok(Vec::new());
    }

    let mut matched_urls: Vec<String> = Vec::new();
    let mut seen = HashSet::new();

    // 1. Direct slug probe on page 1 (fast hit for exact titles like "stardew valley")
    let direct_slug = words.join("-");
    let direct_url = format!("{}/{}", BASE_URL, direct_slug);
    if page == 1 {
        if let Ok(html) = net::fetch_html(&direct_url) {
            if html.contains("<article class=\"sac\">") && html.contains("id=\"DAPK\"") {
                seen.insert(direct_url.clone());
                matched_urls.push(direct_url);
            }
        }
    }

    // 2. Match against sitemap URL index
    if let Ok(index) = get_or_build_url_index() {
        for u in index {
            if seen.contains(&u) {
                continue;
            }
            let slug = u.trim_start_matches(BASE_URL).to_lowercase();
            if words.iter().all(|w| slug.contains(w)) {
                seen.insert(u.clone());
                matched_urls.push(u);
            }
        }
    }

    let per_page = 12;
    let start = (page.saturating_sub(1)) * per_page;
    if start >= matched_urls.len() {
        return Ok(Vec::new());
    }
    let slice = &matched_urls[start..(start + per_page).min(matched_urls.len())];

    // Fetch matching detail pages in parallel to populate real titles, icons, and versions
    let mut handles = Vec::new();
    for u in slice {
        let u_clone = u.clone();
        handles.push(std::thread::spawn(move || {
            let html = net::fetch_html(&u_clone).ok()?;
            parse_detail_as_item(&u_clone, &html)
        }));
    }

    let mut items = Vec::new();
    for h in handles {
        if let Ok(Some(item)) = h.join() {
            items.push(item);
        }
    }

    Ok(items)
}

fn parse_detail_as_item(url: &str, html: &str) -> Option<AppItem> {
    if !html.contains("<article class=\"sac\">") {
        return None;
    }
    let d = parse_detail(html).ok()?;
    let id = url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();
    let edition = d
        .options
        .first()
        .map(|o| o.size.clone())
        .filter(|s| !s.is_empty() && s != "0 B")
        .unwrap_or_else(|| "APKAward".to_string());

    Some(AppItem {
        id,
        title: d.title,
        version: d.version,
        edition,
        url: url.to_string(),
        icon_url: d.icon_url,
    })
}

/// Fetch and parse APKAward app detail page
pub fn fetch_detail(url: &str) -> Result<AppDetail, String> {
    let html = net::fetch_html(url)?;
    parse_detail(&html)
}

/// Parse APKAward app detail HTML
pub fn parse_detail(html: &str) -> Result<AppDetail, String> {
    let sac = extract_between(html, "<article class=\"sac\">", "</article>")
        .ok_or_else(|| "Không tìm thấy nội dung ứng dụng trên APKAward".to_string())?;

    let mut title = extract_between(sac, "<h1>", "</h1>")
        .map(decode_html_entities)
        .unwrap_or_default()
        .trim()
        .to_string();
    if title.ends_with(" APK") {
        title = title[..title.len() - 4].trim().to_string();
    }
    if title.is_empty() {
        return Err("Không đọc được tên ứng dụng".to_string());
    }

    let emo = extract_between(sac, "<i class=\"emo", "</i>")
        .and_then(|s| s.find('>').map(|i| &s[i + 1..]))
        .map(decode_html_entities)
        .unwrap_or_default()
        .trim()
        .to_string();
    let (version, _) = split_emo(&emo);

    let icon_url = extract_between(sac, "class=\"pic dpicz\"", "</div>")
        .and_then(|pic| extract_between(pic, "<img", ">"))
        .and_then(|img| extract_attr(img, "src"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    // Metadata list (Updated, Processor, Android, Version, Category, Developer, etc.)
    let mut category = "Android".to_string();
    let mut developer = "APKAward".to_string();
    let mut specs: Vec<(String, String)> = Vec::new();
    let after_sac = html.find("</article>").map(|i| &html[i..]).unwrap_or(html);
    if let Some(meta_ul) = extract_between(after_sac, "<ul", "</ul>") {
        let mut p = 0;
        while let Some(li) = extract_between(&meta_ul[p..], "<li", "</li>") {
            let start = meta_ul[p..].find("<li").unwrap_or(0) + 3;
            p += start + li.len();
            if let (Some(k_raw), Some(v_raw)) = (
                extract_between(li, "<strong>", "</strong>"),
                extract_between(li, "<span>", "</span>"),
            ) {
                let k = decode_html_entities(k_raw).trim().to_string();
                let v = decode_html_entities(v_raw)
                    .split_whitespace()
                    .collect::<Vec<&str>>()
                    .join(" ")
                    .trim_end_matches(',')
                    .trim()
                    .to_string();
                if k.is_empty() || v.is_empty() || k.eq_ignore_ascii_case("Report") {
                    continue;
                }
                if k.eq_ignore_ascii_case("Category") {
                    category = v.clone();
                } else if k.eq_ignore_ascii_case("Developer") {
                    developer = v.clone();
                }
                specs.push((k, v));
            }
        }
    }

    // Screenshots inside <div class="image-x">...</div>
    let mut screenshots = Vec::new();
    if let Some(img_box) = extract_between(html, "class=\"image-x\"", "</div>") {
        let mut p = 0;
        while let Some(img_tag) = extract_between(&img_box[p..], "<img", ">") {
            let start = img_box[p..].find("<img").unwrap_or(0) + 4;
            p += start + img_tag.len();
            if let Some(src) = extract_attr(img_tag, "src") {
                let s = src.trim();
                if !s.is_empty() && !screenshots.iter().any(|x| x == s) {
                    screenshots.push(s.to_string());
                }
            }
        }
    }

    // Description inside <div class="flashBox">...</div> (stop before download buttons)
    let mut description = String::new();
    if let Some(flash) = extract_between(html, "<div class=\"flashBox\">", "<div class=\"btnmobieapk\"")
        .or_else(|| extract_between(html, "<div class=\"flashBox\">", "<div id=\"DAPK\""))
    {
        let body = if let Some(after_shots) = flash.find("class=\"image-x\"").and_then(|i| flash[i..].find("</div>").map(|e| &flash[i + e + 6..])) {
            after_shots
        } else {
            flash
        };
        description = html_to_paragraphs(body);
    }

    // Download options inside <div id="DAPK" ...>
    let mut options = Vec::new();
    if let Some(dapk) = extract_between(html, "id=\"DAPK\"", "<div rel=\"nofollow\"")
        .or_else(|| extract_between(html, "id=\"DAPK\"", "<!--"))
        .or_else(|| html.find("id=\"DAPK\"").map(|i| &html[i..]))
    {
        let mut p = 0;
        while let Some(a_block) = extract_between(&dapk[p..], "<a ", "</a>") {
            let start = dapk[p..].find("<a ").unwrap_or(0) + 3;
            p += start + a_block.len();

            if !a_block.contains("aabbadownpk") {
                continue;
            }
            let href = match extract_between(a_block, "href=\"", "\"") {
                Some(h) => {
                    if h.starts_with("http") {
                        h.to_string()
                    } else if h.starts_with('/') {
                        format!("{}{}", BASE_URL, h)
                    } else {
                        continue;
                    }
                }
                None => continue,
            };

            let size_raw = extract_between(a_block, "class=\"zipsize\">", "</i>")
                .map(decode_html_entities)
                .unwrap_or_default();
            let size = parse_size_str(&size_raw).unwrap_or_else(|| size_raw.trim().to_string());
            let size_bytes = parse_size_to_bytes(&size);

            let mod_note = extract_between(a_block, "class=\"modjso\">", "</div>")
                .map(decode_html_entities)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let opt_title_raw = extract_between(a_block, "class=\"bbadown\">", "<div class=\"modjso\"")
                .or_else(|| extract_between(a_block, "class=\"bbadown\">", "<i class=\"zipsize\""))
                .map(decode_html_entities)
                .unwrap_or_else(|| "Download APK".to_string());
            let mut opt_title = opt_title_raw.trim().to_string();
            if let Some(ref m) = mod_note {
                opt_title = format!("{} {}", opt_title, m);
            }

            let upper = opt_title.to_uppercase();
            let kind = if upper.contains("XAPK") {
                "XAPK".to_string()
            } else if upper.contains("ZIP") || upper.contains("OBB") {
                "ZIP".to_string()
            } else {
                "APK".to_string()
            };

            options.push(DownloadOption {
                title: opt_title,
                kind,
                size: if size.is_empty() { "N/A".to_string() } else { size },
                size_bytes,
                note: mod_note,
                page_url: href,
                direct_url: None,
                filename: None,
            });
        }
    }

    Ok(AppDetail {
        title,
        version,
        developer,
        category,
        specs,
        description,
        note: None,
        icon_url,
        screenshots,
        options,
    })
}

/// Extract direct APK/XAPK/ZIP download link from APKAward download page
/// Returns (direct_url, filename, optional_size_str)
pub fn parse_direct_download(html: &str) -> Option<(String, String, Option<String>)> {
    let mut pos = 0;
    while let Some(a_start) = html[pos..].find("<a ") {
        let abs = pos + a_start;
        let rest = &html[abs..];
        let a_end = match rest.find("</a>") {
            Some(e) => e + 4,
            None => break,
        };
        let block = &rest[..a_end];
        pos = abs + a_end;

        let href = match extract_between(block, "href=\"", "\"") {
            Some(h) => h.trim(),
            None => continue,
        };

        let lower = href.to_lowercase();
        let is_dl_host = lower.contains("apkawards.com/apk/")
            || lower.contains("apkawards.com/obb/")
            || lower.contains(".apk")
            || lower.contains(".xapk")
            || lower.contains(".zip");

        if href.starts_with("http") && is_dl_host && !lower.contains("obqj2.com") {
            let filename = href
                .split('?')
                .next()
                .unwrap_or(href)
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("app.apk")
                .to_string();

            let text = decode_html_entities(block).replace(['(', ')'], " ");
            let size_str = parse_size_str(&text);
            return Some((href.to_string(), filename, size_str));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_apkaward_catalog_card() {
        let html = r#"
        <article>
        <div class="row apkbox"><a href="https://apkaward.com/stardew-valley" class="pic" title="Stardew Valley APK "><img src="https://dl.apkawards.com/moda/dl10/games/com.chucklefish.stardewvalley/img/com.chucklefish.stardewvalley.png" alt="Stardew Valley" width="106" height="106"/></a>
        <div class="apkinfo">
        <strong><a href="https://apkaward.com/stardew-valley">Stardew Valley</a> <i class="emo cmz">1.6.15.3 + Mod: Money</i></strong>
        </div></div></article>
        "#;
        let items = parse_catalog(html);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Stardew Valley");
        assert_eq!(items[0].version, "1.6.15.3");
        assert_eq!(items[0].edition, "Mod: Money");
        assert_eq!(items[0].url, "https://apkaward.com/stardew-valley");
        assert!(items[0].icon_url.as_deref().unwrap().contains("stardewvalley.png"));
    }

    #[test]
    fn test_parse_apkaward_detail_and_direct() {
        let detail_html = r#"
        <div class="content_box main row"><article class="sac"><div class="row apkbox" name="titleapk"><div class="pic dpicz"><img src="https://dl.apkawards.com/icon.png" alt="Test" /></div>
        <div class="apkinfo"><div class="hzlp"><h1>Stardew Valley APK</h1><strong class="sing"><i class="emo">1.6.15.3 + Mod: Money</i></strong></div></div></div></article>
        <div class="flashBox"><div class="image-x"><img src="https://dl.apkawards.com/shot1.webp" /></div><p>Farm RPG game.</p></div>
        <div id="DAPK"><div class="like-apk-file"><div class="newapksdw row">
        <a class="aabbadownpk" href="/2289/download/stardew-valley-v1.6.15.3-apk" rel="nofollow"><div class="bbadown">Download Stardew Valley v1.6.15.3.apk<div class="modjso"><span>+ Full</span></div><i class="zipsize">297 MB</i></div></a>
        </div></div></div><div rel="nofollow" class="bidgear728"></div>
        "#;
        let d = parse_detail(detail_html).expect("parse detail");
        assert_eq!(d.title, "Stardew Valley");
        assert_eq!(d.version, "1.6.15.3");
        assert_eq!(d.screenshots.len(), 1);
        assert_eq!(d.options.len(), 1);
        assert_eq!(d.options[0].size, "297 MB");
        assert_eq!(d.options[0].page_url, "https://apkaward.com/2289/download/stardew-valley-v1.6.15.3-apk");

        let dl_html = r#"<a class="down" href="https://dl71.apkawards.com/apk/dl10/com.chucklefish.stardewvalley/com.chucklefish.stardewvalley_1.6.15.3-APK_Award.apk">Download (297 MB)</a>"#;
        let (url, fname, sz) = parse_direct_download(dl_html).expect("parse direct");
        assert!(url.contains("dl71.apkawards.com"));
        assert_eq!(fname, "com.chucklefish.stardewvalley_1.6.15.3-APK_Award.apk");
        assert_eq!(sz, Some("297 MB".to_string()));
    }
}
