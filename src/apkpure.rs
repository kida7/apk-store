//! APKPure API integration: client for tapi.pureapk.com/v3
//! Provides catalog search, app details, screenshots, and direct download links.
#![allow(dead_code, unused_imports, unused_variables)]

use crate::crawler::{format_bytes, html_to_paragraphs, AppDetail, AppItem, DownloadOption};
use crate::net;
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

const API_BASE: &str = "https://tapi.pureapk.com/v3";
const AUTH_KEY: &str = "qNKrYmW8SSUqJ73k3P2yfMxRTo3sJTR";
const SIGN_SECRET: &str = "d33cb23fd17fda8ea38be504929b77ef";

const USER_AGENT: &str =
    "Dalvik/2.1.0 (Linux; U; Android 14; SM-G955F Build/AP2A.240805.005); APKPure/3.20.6309 (Aegon)";

const PROJECT_A: &str = "{\"device_info\":{\"abis\":[\"arm64-v8a\",\"armeabi-v7a\"],\"android_id\":\"50f838123d9a9c94\",\"brand\":\"samsung\",\"country\":\"United States\",\"country_code\":\"US\",\"imei\":\"\",\"language\":\"en-US\",\"manufacturer\":\"samsung\",\"mode\":\"SM-G955F\",\"os_ver\":\"34\",\"os_ver_name\":\"14\",\"platform\":1,\"product\":\"dream2lte\",\"screen_height\":2888,\"screen_width\":1440},\"host_app_info\":{\"build_no\":\"873\",\"channel\":\"\",\"md5\":\"\",\"pkg_name\":\"com.apkpure.aegon\",\"sdk_ver\":\"3.20.6309\",\"version_code\":3206397,\"version_name\":\"3.20.6309\"},\"net_info\":{\"carrier_code\":0,\"ipv4\":\"\",\"ipv6\":\"\",\"mac_address\":\"\",\"net_type\":1,\"use_vpn\":false,\"wifi_bssid\":\"\",\"wifi_ssid\":\"\"},\"user_info\":{\"auth_key\":\"qNKrYmW8SSUqJ73k3P2yfMxRTo3sJTR\",\"country\":\"United States\",\"country_code\":\"US\",\"guid\":\"\",\"language\":\"en-US\",\"qimei\":\"\",\"qimei_token\":\"\",\"user_id\":\"\",\"uuid\":\"d21fa62b-6842-45e0-811c-d78810e74f88\"}}";

const EXT_INFO: &str = "{\"ext_info\":\"{\\\"gaid\\\":\\\"\\\",\\\"oaid\\\":\\\"\\\"}\",\"lbs_info\":{\"accuracy\":0.0,\"city\":\"\",\"city_code\":0,\"country\":\"\",\"country_code\":\"\",\"district\":\"\",\"latitude\":0.0,\"longitude\":0.0,\"province\":\"\",\"street\":\"\"}}";

const SEQUENCE: &str = "d21fa62b-6842-45e0-811c-d78810e74f88";

/// Parse a numeric u64 from a JSON value that can be either an integer or a string
pub fn parse_json_u64(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    if let Some(s) = v.as_str() {
        if let Ok(n) = s.trim().parse::<u64>() {
            return Some(n);
        }
    }
    None
}

/// Standard RFC 1321 MD5 hash calculation
pub fn md5(data: &[u8]) -> String {
    let mut a: u32 = 0x67452301;
    let mut b: u32 = 0xefcdab89;
    let mut c: u32 = 0x98badcfe;
    let mut d: u32 = 0x10325476;

    let s: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5,  9, 14, 20, 5,  9, 14, 20, 5,  9, 14, 20, 5,  9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];

    let k: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee,
        0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be,
        0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa,
        0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c,
        0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05,
        0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039,
        0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1,
        0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 16];
        for i in 0..16 {
            w[i] = u32::from_le_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }

        let (mut aa, mut bb, mut cc, mut dd) = (a, b, c, d);

        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((bb & cc) | (!bb & dd), i),
                16..=31 => ((dd & bb) | (!dd & cc), (5 * i + 1) % 16),
                32..=47 => (bb ^ cc ^ dd, (3 * i + 5) % 16),
                _ => (cc ^ (bb | !dd), (7 * i) % 16),
            };
            let temp = dd;
            dd = cc;
            cc = bb;
            bb = bb.wrapping_add((aa.wrapping_add(f).wrapping_add(k[i]).wrapping_add(w[g])).rotate_left(s[i]));
            aa = temp;
        }

        a = a.wrapping_add(aa);
        b = b.wrapping_add(bb);
        c = c.wrapping_add(cc);
        d = d.wrapping_add(dd);
    }

    let result = [
        a.to_le_bytes(),
        b.to_le_bytes(),
        c.to_le_bytes(),
        d.to_le_bytes(),
    ].concat();

    let mut hex = String::with_capacity(32);
    for byte in result {
        use std::fmt::Write;
        let _ = write!(hex, "{:02x}", byte);
    }
    hex
}

fn base_headers<'a>() -> [(&'a str, &'a str); 5] {
    [
        ("User-Agent", USER_AGENT),
        ("Ual-Access-Businessid", "projecta"),
        ("Ual-Access-ProjectA", PROJECT_A),
        ("Ual-Access-ExtInfo", EXT_INFO),
        ("Ual-Access-Sequence", SEQUENCE),
    ]
}

/// Search applications on APKPure
pub fn search_apps(query: &str, page: usize) -> Result<Vec<AppItem>, String> {
    let encoded_key = url_encode(query);
    let url = format!(
        "{}/search_query_new?hl=en-US&key={}&page={}&search_type=active_search",
        API_BASE, encoded_key, page
    );

    let raw = net::fetch_with_headers(&url, &base_headers())?;
    parse_search_response(&raw)
}

/// Fetch catalog items for a category tab
pub fn fetch_catalog(category_key: &str, page: usize) -> Result<Vec<AppItem>, String> {
    let key = match category_key {
        "ports" | "emulator" => "emulator",
        "apps" | "tools" => "tools",
        "top" | "popular" => "popular games",
        _ => "games",
    };
    search_apps(key, page)
}

/// Parse search query JSON output into AppItem list
fn parse_search_response(json_str: &str) -> Result<Vec<AppItem>, String> {
    let root: Value = serde_json::from_str(json_str).map_err(|e| format!("JSON parse error: {}", e))?;
    let mut items = Vec::new();
    let mut seen_pkgs = std::collections::HashSet::new();

    if let Some(sections) = root["data"]["data"].as_array() {
        for sec in sections {
            if let Some(data_arr) = sec["data"].as_array() {
                for item in data_arr {
                    // Filter ads and sponsored promotions
                    if item["ad"].as_bool() == Some(true)
                        || item["ad_source_type"].as_i64().unwrap_or(0) != 0
                    {
                        continue;
                    }

                    let ai = &item["app_info"];
                    let pkg = ai["package_name"].as_str()
                        .or_else(|| item["package_name"].as_str())
                        .unwrap_or("")
                        .trim();
                    if pkg.is_empty() || seen_pkgs.contains(pkg) {
                        continue;
                    }

                    let title = ai["title"].as_str()
                        .or_else(|| item["title"].as_str())
                        .unwrap_or(pkg)
                        .trim()
                        .to_string();

                    // Filter out generic single-word spam placeholder titles like "games", "game"
                    let title_lower = title.to_lowercase();
                    if title_lower == "games" || title_lower == "game" {
                        continue;
                    }

                    seen_pkgs.insert(pkg.to_string());

                    let ver = ai["version_name"].as_str()
                        .or_else(|| item["version_name"].as_str())
                        .unwrap_or("")
                        .to_string();

                    let icon_url = ai["icon"]["thumbnail"]["url"].as_str()
                        .or_else(|| ai["icon"]["original"]["url"].as_str())
                        .or_else(|| ai["icon_url"].as_str())
                        .or_else(|| item["icon_url"].as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string());

                    let size_bytes = parse_json_u64(&ai["asset"]["size"])
                        .or_else(|| parse_json_u64(&item["asset"]["size"]))
                        .unwrap_or(0);

                    let edition = if size_bytes > 0 {
                        format_bytes(size_bytes)
                    } else {
                        "APKPure".to_string()
                    };

                    items.push(AppItem {
                        id: pkg.to_string(),
                        title,
                        version: ver,
                        edition,
                        url: format!("apkpure://{}", pkg),
                        icon_url,
                    });
                }
            }
        }
    }

    Ok(items)
}

/// Fetch complete app details and available download options from APKPure
pub fn fetch_detail(pkg_name: &str) -> Result<AppDetail, String> {
    let pkg = pkg_name.strip_prefix("apkpure://").unwrap_or(pkg_name).trim();

    let body = format!("{{\"package_name\":\"{}\",\"hl\":\"en-US\"}}", pkg);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let ts = now.to_string();
    let nonce = format!("{:08}", (now % 89999999) + 10000000);
    let to_sign = format!("{}{}{}{}", body, ts, SIGN_SECRET, nonce);
    let sig = md5(to_sign.as_bytes());

    let headers = [
        ("User-Agent", USER_AGENT),
        ("Ual-Access-Businessid", "projecta"),
        ("Ual-Access-ProjectA", PROJECT_A),
        ("Ual-Access-ExtInfo", EXT_INFO),
        ("Ual-Access-Sequence", SEQUENCE),
        ("Ual-Access-Signature", &sig),
        ("Ual-Access-Nonce", &nonce),
        ("Ual-Access-Timestamp", &ts),
        ("Content-Type", "application/json; charset=utf-8"),
    ];

    let url = format!("{}/get_app_detail", API_BASE);
    let raw = net::post_json(&url, &body, &headers)?;
    let root: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON parse error: {}", e))?;
    let d = &root["app_detail"];

    if d.is_null() {
        return Err(format!("Không tìm thấy thông tin gói: {}", pkg));
    }

    let title = d["title"].as_str().unwrap_or(pkg).to_string();
    let version = d["version_name"].as_str().unwrap_or("").to_string();
    let developer = d["developer"].as_str().unwrap_or("APKPure").to_string();
    let category = d["category_name"].as_str().unwrap_or("Android").to_string();

    let desc_raw = d["description"].as_str()
        .or_else(|| d["description_short"].as_str())
        .unwrap_or("");
    let desc = html_to_paragraphs(desc_raw);

    let mut specs: Vec<(String, String)> = Vec::new();
    if let Some(nc) = d["native_code"].as_array() {
        let abis: Vec<String> = nc.iter().filter_map(|v| v.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect();
        if !abis.is_empty() {
            specs.push(("Processor".to_string(), abis.join(", ")));
        }
    }
    if let Some(sdk) = d["sdk_version"].as_str().filter(|s| !s.trim().is_empty()) {
        specs.push(("Android".to_string(), format!("API {}+", sdk.trim())));
    }
    if let Some(ud) = d["update_date"].as_str().filter(|s| s.len() >= 10) {
        specs.push(("Updated".to_string(), ud[..10].to_string()));
    }
    specs.push(("Category".to_string(), category.clone()));
    specs.push(("Package".to_string(), pkg.to_string()));

    let note = d["whatsnew"].as_str().map(|s| s.trim().to_string());

    let icon_url = d["icon"]["thumbnail"]["url"].as_str()
        .or_else(|| d["icon"]["original"]["url"].as_str())
        .or_else(|| d["icon_url"].as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let mut screenshots = Vec::new();
    if let Some(arr) = d["screenshots"].as_array() {
        for s in arr {
            if let Some(u) = s["thumbnail"]["url"].as_str().or_else(|| s["original"]["url"].as_str()) {
                let u = u.trim();
                if !u.is_empty() {
                    screenshots.push(u.to_string());
                }
            }
        }
    }

    let mut options = Vec::new();
    let asset = &d["asset"];
    if let Some(dl_url) = asset["url"].as_str() {
        if !dl_url.is_empty() {
            let kind = asset["type"].as_str().unwrap_or("APK").to_uppercase();
            let size = parse_json_u64(&asset["size"]).unwrap_or(0);
            let ext = kind.to_lowercase();
            let safe_title = title.replace(' ', "-").replace('/', "-");
            let filename = format!("{}-{}.{}", safe_title, version, ext);

            options.push(DownloadOption {
                title: format!("Bản mới nhất ({})", version),
                kind,
                size: format_bytes(size),
                size_bytes: size,
                note: note.clone(),
                page_url: dl_url.to_string(),
                direct_url: Some(dl_url.to_string()),
                filename: Some(filename),
            });
        }
    }

    // Also fetch historical versions to allow downloading older builds
    if let Ok(his_versions) = fetch_history_versions(pkg, &title) {
        for opt in his_versions {
            if !options.iter().any(|o| o.title == opt.title) {
                options.push(opt);
            }
        }
    }

    Ok(AppDetail {
        title,
        version,
        developer,
        category,
        specs,
        description: desc,
        note,
        icon_url,
        screenshots,
        options,
    })
}

/// Fetch older releases from get_app_his_version
fn fetch_history_versions(pkg: &str, app_title: &str) -> Result<Vec<DownloadOption>, String> {
    let url = format!("{}/get_app_his_version?package_name={}&hl=en-US", API_BASE, pkg);
    let raw = net::fetch_with_headers(&url, &base_headers())?;
    let root: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON parse error: {}", e))?;
    let mut options = Vec::new();

    if let Some(arr) = root["version_list"].as_array() {
        for v in arr {
            let ver_name = v["version_name"].as_str().unwrap_or("").to_string();
            let asset = &v["asset"];
            if let Some(dl_url) = asset["url"].as_str() {
                if !dl_url.is_empty() {
                    let kind = asset["type"].as_str().unwrap_or("APK").to_uppercase();
                    let size = parse_json_u64(&asset["size"]).unwrap_or(0);
                    let ext = kind.to_lowercase();
                    let safe_title = app_title.replace(' ', "-").replace('/', "-");
                    let filename = format!("{}-{}.{}", safe_title, ver_name, ext);

                    options.push(DownloadOption {
                        title: format!("Phiên bản {}", ver_name),
                        kind,
                        size: format_bytes(size),
                        size_bytes: size,
                        note: None,
                        page_url: dl_url.to_string(),
                        direct_url: Some(dl_url.to_string()),
                        filename: Some(filename),
                    });
                }
            }
        }
    }

    Ok(options)
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'~' {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{:02X}", b);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_md5_rfc_vectors() {
        assert_eq!(md5(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5(b"a"), "0cc175b9c0f1b6a831c399e269772661");
        assert_eq!(md5(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(md5(b"message digest"), "f96b697d7cb7938d525a2f31aaf161d0");
    }

    #[test]
    fn test_parse_json_u64() {
        assert_eq!(parse_json_u64(&serde_json::json!(123456789u64)), Some(123456789));
        assert_eq!(parse_json_u64(&serde_json::json!("123456789")), Some(123456789));
        assert_eq!(parse_json_u64(&serde_json::json!("  98765  ")), Some(98765));
        assert_eq!(parse_json_u64(&serde_json::json!(null)), None);
        assert_eq!(parse_json_u64(&serde_json::json!("not_a_number")), None);
    }

    #[test]
    fn test_parse_search_json() {
        let sample = r#"{
            "data": {
                "data": [
                    {
                        "type": "search_result_common_rank_app_bar",
                        "data": [
                            {
                                "ad": false,
                                "ad_source_type": 0,
                                "app_info": {
                                    "title": "PPSSPP",
                                    "package_name": "org.ppsspp.ppsspp",
                                    "version_name": "v1.20.4",
                                    "icon_url": "",
                                    "icon": {
                                        "thumbnail": {
                                            "url": "https://image.winudf.com/icon.png"
                                        }
                                    },
                                    "asset": { "size": "25075045" }
                                }
                            },
                            {
                                "ad": true,
                                "ad_source_type": 1,
                                "app_info": {
                                    "title": "Ad App",
                                    "package_name": "com.ad.app"
                                }
                            },
                            {
                                "ad": false,
                                "ad_source_type": 0,
                                "app_info": {
                                    "title": "games",
                                    "package_name": "com.spam.games"
                                }
                            }
                        ]
                    }
                ]
            }
        }"#;
        let items = parse_search_response(sample).expect("parse search response");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "PPSSPP");
        assert_eq!(items[0].id, "org.ppsspp.ppsspp");
        assert_eq!(items[0].version, "v1.20.4");
        assert_eq!(items[0].url, "apkpure://org.ppsspp.ppsspp");
        assert_eq!(items[0].icon_url, Some("https://image.winudf.com/icon.png".to_string()));
        assert!(items[0].edition.contains("MB"));
    }
}

