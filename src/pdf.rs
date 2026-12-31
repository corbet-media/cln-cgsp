//! Pure-Rust PDF 1.4+ structure and content-stream inspector for `cgsp` checks.
//!
//! Reads `/MediaBox`, `/TrimBox`, `/BleedBox`, `/Font` `/BaseFont` names, text operators
//! (`BT..ET`, `Tf`, `Tm`/`Td`/`TD`, `Tj`/`TJ`), colour operators (`rg`/`RG`/`g`/`G`), and vector
//! stroke paths (`m`, `l`, `re`, `S`, `f`) from uncompressed and `/FlateDecode` PDF streams.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;

use flate2::read::ZlibDecoder;

use crate::plan::PT_PER_MM;

#[derive(Clone, Debug)]
pub struct PdfBoxPt {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl PdfBoxPt {
    pub fn width_mm(&self) -> f64 {
        (self.x1 - self.x0) / PT_PER_MM
    }
    pub fn height_mm(&self) -> f64 {
        (self.y1 - self.y0) / PT_PER_MM
    }
}

#[derive(Clone, Debug)]
pub struct PdfTextSpan {
    pub text: String,
    pub x_pt: f64,
    pub y_pt: f64,
    pub font_key: String,
    pub font_pt: f64,
    pub fill_rgb: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct PdfLineSegment {
    pub x0_pt: f64,
    pub y0_pt: f64,
    pub x1_pt: f64,
    pub y1_pt: f64,
    pub stroke_rgb: [f64; 3],
    pub width_pt: f64,
    pub dash: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct PdfRect {
    pub x_pt: f64,
    pub y_pt: f64,
    pub w_pt: f64,
    pub h_pt: f64,
    pub fill_rgb: Option<[f64; 3]>,
}

#[derive(Clone, Debug)]
pub struct PdfPageInfo {
    pub page_number: u32,
    pub media_box: PdfBoxPt,
    pub trim_box: Option<PdfBoxPt>,
    pub bleed_box: Option<PdfBoxPt>,
    pub fonts: BTreeMap<String, String>,
    pub text_spans: Vec<PdfTextSpan>,
    pub lines: Vec<PdfLineSegment>,
    pub rects: Vec<PdfRect>,
    pub all_rgb_colors: Vec<[f64; 3]>,
    pub color_uses: Vec<([f64; 3], f64, f64)>,
    pub stream_readable: bool,
}

impl PdfPageInfo {
    pub fn effective_trim(&self) -> &PdfBoxPt {
        self.trim_box.as_ref().unwrap_or(&self.media_box)
    }
}

#[derive(Clone, Debug)]
pub struct ParsedPdf {
    pub version: String,
    pub pages: Vec<PdfPageInfo>,
    pub info_title: Option<String>,
    pub has_tags: bool,
    pub lang: Option<String>,
    pub alt_texts: Vec<String>,
    pub bookmarks: Vec<String>,
    pub page_labels: Vec<String>,
    pub fonts_embedded: bool,
    pub image_xobject_count: usize,
}

struct PdfObject {
    dict: String,
    stream: Option<Vec<u8>>,
}

pub fn parse_pdf(bytes: &[u8]) -> Result<ParsedPdf, String> {
    if !bytes.starts_with(b"%PDF-") {
        return Err("missing %PDF- header".to_owned());
    }
    let tail_start = bytes.len().saturating_sub(1024);
    if !bytes[tail_start..].windows(5).any(|w| w == b"%%EOF") {
        return Err("missing %%EOF trailer".to_owned());
    }
    let first_nl = bytes
        .iter()
        .position(|&b| b == b'\n' || b == b'\r')
        .unwrap_or(bytes.len().min(16));
    let version = String::from_utf8_lossy(&bytes[5..first_nl])
        .trim()
        .to_owned();

    let objects = parse_objects(bytes);
    if objects.is_empty() {
        return Err("no indirect PDF objects found".to_owned());
    }
    let has_objstm = objects
        .values()
        .any(|o| o.dict.contains("/Type /ObjStm") || o.dict.contains("/Type/ObjStm"));

    let catalog = objects
        .values()
        .find(|o| o.dict.contains("/Type /Catalog") || o.dict.contains("/Type/Catalog"))
        .ok_or_else(|| "missing /Type /Catalog object".to_owned())?;

    let pages_ref = extract_ref(&catalog.dict, "/Pages")
        .ok_or_else(|| "Catalog missing /Pages reference".to_owned())?;
    let pages_root = objects
        .get(&pages_ref)
        .ok_or_else(|| format!("missing /Pages object {pages_ref}"))?;

    let mut page_ids = Vec::new();
    collect_page_ids(&objects, pages_ref, &mut page_ids, 0);
    if page_ids.is_empty() {
        // Fallback: collect all /Type /Page objects in object number order.
        for (&id, obj) in &objects {
            if is_leaf_page(&obj.dict) {
                page_ids.push(id);
            }
        }
    }
    if page_ids.is_empty() {
        return Err("PDF contains zero /Type /Page objects".to_owned());
    }

    let root_media = extract_box(&pages_root.dict, "/MediaBox");

    let mut all_fonts_embedded = !page_ids.is_empty();
    let mut saw_any_font = false;
    let mut image_xobject_count = 0usize;

    let mut pages = Vec::with_capacity(page_ids.len());
    for (idx, pid) in page_ids.iter().enumerate() {
        let obj = objects
            .get(pid)
            .ok_or_else(|| format!("missing page object {pid}"))?;
        let media_box = extract_box(&obj.dict, "/MediaBox")
            .or_else(|| root_media.clone())
            .ok_or_else(|| format!("page {} missing /MediaBox", idx + 1))?;
        let trim_box = extract_box(&obj.dict, "/TrimBox");
        let bleed_box = extract_box(&obj.dict, "/BleedBox");

        let font_info = collect_fonts_and_cmaps(&objects, &obj.dict);
        if !font_info.names.is_empty() {
            saw_any_font = true;
            if !font_info.all_embedded {
                all_fonts_embedded = false;
            }
        }
        let color_spaces = collect_colorspaces(&objects, &obj.dict);
        let image_xobjects = collect_image_xobjects(&objects, &obj.dict);
        image_xobject_count += image_xobjects.len();
        let content_refs = extract_contents_refs(&obj.dict);
        let mut combined_stream = Vec::new();
        let mut stream_readable = !has_objstm;
        for cid in content_refs {
            if let Some(cobj) = objects.get(&cid)
                && let Some(raw) = &cobj.stream
            {
                match decode_stream(&cobj.dict, raw) {
                    Ok(dec) => {
                        combined_stream.extend_from_slice(&dec);
                        combined_stream.push(b'\n');
                    }
                    Err(_) => stream_readable = false,
                }
            } else {
                stream_readable = false;
            }
        }

        let parsed = if stream_readable {
            parse_content_stream(
                &combined_stream,
                &image_xobjects,
                &font_info.cmaps,
                &color_spaces,
            )
        } else {
            ParsedStream {
                spans: Vec::new(),
                lines: Vec::new(),
                rects: Vec::new(),
                colors: Vec::new(),
                color_uses: Vec::new(),
                complete: false,
            }
        };
        stream_readable = stream_readable && parsed.complete;

        pages.push(PdfPageInfo {
            page_number: (idx + 1) as u32,
            media_box,
            trim_box,
            bleed_box,
            fonts: font_info.names,
            text_spans: parsed.spans,
            lines: parsed.lines,
            rects: parsed.rects,
            all_rgb_colors: parsed.colors,
            color_uses: parsed.color_uses,
            stream_readable,
        });
    }

    let tail_slice = std::str::from_utf8(&bytes[bytes.len().saturating_sub(2048)..]).unwrap_or("");
    let info_title = extract_ref(tail_slice, "/Info")
        .and_then(|id| objects.get(&id))
        .and_then(|o| extract_pdf_string(&o.dict, "/Title"))
        .or_else(|| {
            objects
                .values()
                .filter(|o| {
                    o.dict.contains("/Title")
                        && !o.dict.contains("/Parent")
                        && !o.dict.contains("/RoleMap")
                        && !o.dict.contains("/StructElem")
                })
                .find_map(|o| extract_pdf_string(&o.dict, "/Title"))
        });

    let has_tags =
        extract_ref(&catalog.dict, "/StructTreeRoot").is_some_and(|id| objects.contains_key(&id));
    let lang = extract_pdf_string(&catalog.dict, "/Lang");
    let alt_texts = collect_alt_texts(&objects);
    let bookmarks = collect_bookmarks(&objects, &catalog.dict);
    let page_labels = collect_page_labels(&objects, &catalog.dict);

    Ok(ParsedPdf {
        version,
        pages,
        info_title,
        has_tags,
        lang,
        alt_texts,
        bookmarks,
        page_labels,
        fonts_embedded: saw_any_font && all_fonts_embedded,
        image_xobject_count,
    })
}

/// Walks `/Catalog -> /Pages -> /Kids` in reading order and returns leaf `/Page` object IDs.
pub fn catalog_page_ids(bytes: &[u8]) -> Result<Vec<u32>, String> {
    let objects = parse_objects(bytes);
    let catalog = objects
        .values()
        .find(|o| o.dict.contains("/Type /Catalog") || o.dict.contains("/Type/Catalog"))
        .ok_or_else(|| "missing /Type /Catalog object".to_owned())?;
    let pages_ref = extract_ref(&catalog.dict, "/Pages")
        .ok_or_else(|| "Catalog missing /Pages reference".to_owned())?;
    let mut page_ids = Vec::new();
    collect_page_ids(&objects, pages_ref, &mut page_ids, 0);
    if page_ids.is_empty() {
        return Err("PDF /Pages tree contains zero leaf /Page objects".to_owned());
    }
    Ok(page_ids)
}

/// Returns `(id, start_offset, end_offset_inclusive_of_endobj)` for every indirect object before `xref`.
pub fn slice_indirect_objects(bytes: &[u8]) -> Result<Vec<(u32, usize, usize)>, String> {
    let limit = rfind_bytes(bytes, b"\nxref")
        .map(|p| p + 1)
        .or_else(|| rfind_bytes(bytes, b"\r\nxref").map(|p| p + 2))
        .unwrap_or(bytes.len());
    let body = &bytes[..limit];
    let mut objs = Vec::new();
    let mut i = 0usize;
    while i < body.len() {
        if body[i].is_ascii_digit()
            && (i == 0 || body[i - 1] == b'\n' || body[i - 1] == b'\r')
            && let Some((obj_num, body_start)) = parse_obj_header(body, i)
        {
            let header_info = scan_object_header(body, body_start);
            if let Some(st_rel) = header_info.stream_kw {
                let dict_part = String::from_utf8_lossy(&body[body_start..st_rel]);
                let mut s_start = st_rel + 6;
                if s_start < body.len() && body[s_start] == b'\r' {
                    s_start += 1;
                }
                if s_start < body.len() && body[s_start] == b'\n' {
                    s_start += 1;
                }
                if let Some(decl_len) = extract_int(&dict_part, "/Length")
                    && s_start + decl_len <= body.len()
                    && let Some(end_pos) = find_bytes(body, s_start + decl_len, b"endobj")
                {
                    objs.push((obj_num, i, end_pos + 6));
                    i = end_pos + 6;
                    continue;
                }
                if let Some(end_pos) = find_bytes(body, s_start, b"endobj") {
                    objs.push((obj_num, i, end_pos + 6));
                    i = end_pos + 6;
                    continue;
                }
            } else if let Some(end_pos) = header_info.endobj_kw {
                objs.push((obj_num, i, end_pos + 6));
                i = end_pos + 6;
                continue;
            }
        }
        i += 1;
    }
    if objs.is_empty() {
        return Err("failed to locate indirect PDF objects".to_owned());
    }
    Ok(objs)
}

/// Validates classic PDF `startxref` and `xref` entry byte offsets against indirect object headers.
pub fn validate_xref(bytes: &[u8]) -> Result<(), String> {
    let tail = bytes.len().saturating_sub(256);
    let sx_pos = rfind_bytes(&bytes[tail..], b"startxref")
        .map(|p| tail + p)
        .ok_or_else(|| "missing startxref marker".to_owned())?;
    let after_sx = std::str::from_utf8(&bytes[sx_pos + 9..])
        .map_err(|_| "non-UTF8 startxref".to_owned())?
        .trim_start();
    let sx_digits_end = after_sx
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after_sx.len());
    if sx_digits_end == 0 {
        return Err("missing numeric offset after startxref".to_owned());
    }
    let xref_off: usize = after_sx[..sx_digits_end]
        .parse()
        .map_err(|_| "invalid startxref offset".to_owned())?;
    if !bytes
        .get(xref_off..)
        .is_some_and(|s| s.starts_with(b"xref"))
    {
        return Err(format!(
            "startxref offset {xref_off} does not point to xref table"
        ));
    }
    let trailer_pos = find_bytes(bytes, xref_off, b"trailer")
        .ok_or_else(|| "xref table missing trailer".to_owned())?;
    let xref_text = std::str::from_utf8(&bytes[xref_off + 4..trailer_pos])
        .map_err(|_| "non-UTF8 xref table".to_owned())?;
    let mut next_id: Option<u32> = None;
    let mut rem_count: u32 = 0;
    for raw in xref_text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if rem_count == 0 && toks.len() == 2 {
            next_id = Some(
                toks[0]
                    .parse()
                    .map_err(|_| format!("invalid xref subsection start {:?}", toks[0]))?,
            );
            rem_count = toks[1]
                .parse()
                .map_err(|_| format!("invalid xref subsection count {:?}", toks[1]))?;
        } else if rem_count > 0 && toks.len() == 3 {
            let oid = next_id.unwrap_or(0);
            next_id = Some(oid + 1);
            rem_count -= 1;
            if toks[2] == "n" {
                let off: usize = toks[0]
                    .parse()
                    .map_err(|_| format!("invalid xref offset {:?}", toks[0]))?;
                let gen_num: u32 = toks[1]
                    .parse()
                    .map_err(|_| format!("invalid xref generation {:?}", toks[1]))?;
                let slice = bytes
                    .get(off..off.saturating_add(32).min(bytes.len()))
                    .ok_or_else(|| format!("xref offset {off} for obj {oid} out of bounds"))?;
                let expected = format!("{oid} {gen_num} obj");
                if !slice.starts_with(expected.as_bytes()) {
                    return Err(format!(
                        "xref offset {off} does not start with {expected:?}"
                    ));
                }
            }
        }
    }
    Ok(())
}

fn extract_int(dict: &str, key: &str) -> Option<usize> {
    let idx = dict.find(key)?;
    let rest = dict[idx + key.len()..].trim_start();
    // Ensure it is a direct integer `/Length 123` and not `/Length 12 0 R`.
    let tokens: Vec<&str> = rest.split_whitespace().take(3).collect();
    if tokens.len() == 3 && tokens[2] == "R" {
        return None;
    }
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse::<usize>().ok()
}

fn parse_objects(bytes: &[u8]) -> BTreeMap<u32, PdfObject> {
    let mut map = BTreeMap::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit()
            && (i == 0 || bytes[i - 1] == b'\n' || bytes[i - 1] == b'\r')
            && let Some((obj_num, body_start)) = parse_obj_header(bytes, i)
        {
            let header_info = scan_object_header(bytes, body_start);
            if let Some(st_rel) = header_info.stream_kw {
                let dict_part = String::from_utf8_lossy(&bytes[body_start..st_rel]).into_owned();
                let mut s_start = st_rel + 6;
                if s_start < bytes.len() && bytes[s_start] == b'\r' {
                    s_start += 1;
                }
                if s_start < bytes.len() && bytes[s_start] == b'\n' {
                    s_start += 1;
                }
                if let Some(decl_len) = extract_int(&dict_part, "/Length")
                    && s_start + decl_len <= bytes.len()
                    && let Some(end_pos) = find_bytes(bytes, s_start + decl_len, b"endobj")
                {
                    let raw = &bytes[s_start..s_start + decl_len];
                    map.insert(
                        obj_num,
                        PdfObject {
                            dict: dict_part,
                            stream: Some(raw.to_vec()),
                        },
                    );
                    i = end_pos + 6;
                    continue;
                }
                if let Some(end_pos) = find_bytes(bytes, s_start, b"endobj") {
                    let body = &bytes[s_start..end_pos];
                    let s_end = rfind_bytes(body, b"endstream").unwrap_or(body.len());
                    let mut raw = &body[..s_end];
                    if raw.ends_with(b"\r\n") {
                        raw = &raw[..raw.len() - 2];
                    } else if raw.ends_with(b"\n") || raw.ends_with(b"\r") {
                        raw = &raw[..raw.len() - 1];
                    }
                    map.insert(
                        obj_num,
                        PdfObject {
                            dict: dict_part,
                            stream: Some(raw.to_vec()),
                        },
                    );
                    i = end_pos + 6;
                    continue;
                }
            } else if let Some(end_pos) = header_info.endobj_kw {
                let body = &bytes[body_start..end_pos];
                map.insert(
                    obj_num,
                    PdfObject {
                        dict: String::from_utf8_lossy(body).into_owned(),
                        stream: None,
                    },
                );
                i = end_pos + 6;
                continue;
            }
        }
        i += 1;
    }
    map
}

struct ObjectHeaderScan {
    stream_kw: Option<usize>,
    endobj_kw: Option<usize>,
}

/// Scans an object body outside PDF strings `(...)` / `<...>` so words like `"stream"` or
/// `"endobj"` inside string literals never truncate an object or mimic stream keywords.
fn scan_object_header(bytes: &[u8], body_start: usize) -> ObjectHeaderScan {
    let mut i = body_start;
    let mut dict_depth = 0u32;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'(' {
            i = skip_literal_string(bytes, i + 1);
            continue;
        }
        if b == b'<' && bytes.get(i + 1) == Some(&b'<') {
            dict_depth += 1;
            i += 2;
            continue;
        }
        if b == b'>' && bytes.get(i + 1) == Some(&b'>') {
            dict_depth = dict_depth.saturating_sub(1);
            i += 2;
            continue;
        }
        if b == b'<' {
            i = skip_hex_string(bytes, i + 1);
            continue;
        }
        if b == b'%' {
            while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                i += 1;
            }
            continue;
        }
        if dict_depth == 0
            && bytes[i..].starts_with(b"stream")
            && (i == body_start || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'>')
            && matches!(bytes.get(i + 6), Some(b'\n' | b'\r'))
        {
            return ObjectHeaderScan {
                stream_kw: Some(i),
                endobj_kw: None,
            };
        }
        if dict_depth == 0
            && bytes[i..].starts_with(b"endobj")
            && (i == body_start || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'>')
            && bytes
                .get(i + 6)
                .is_none_or(|c| c.is_ascii_whitespace() || *c == b'%')
        {
            return ObjectHeaderScan {
                stream_kw: None,
                endobj_kw: Some(i),
            };
        }
        i += 1;
    }
    ObjectHeaderScan {
        stream_kw: None,
        endobj_kw: None,
    }
}

fn skip_literal_string(bytes: &[u8], mut i: usize) -> usize {
    let mut depth = 1u32;
    while i < bytes.len() && depth > 0 {
        if bytes[i] == b'\\' {
            i += 2;
        } else if bytes[i] == b'(' {
            depth += 1;
            i += 1;
        } else if bytes[i] == b')' {
            depth -= 1;
            i += 1;
        } else {
            i += 1;
        }
    }
    i
}

fn skip_hex_string(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() {
        let b = bytes[i];
        i += 1;
        if b == b'>' {
            break;
        }
    }
    i
}

fn parse_obj_header(bytes: &[u8], start: usize) -> Option<(u32, usize)> {
    let line_end = find_bytes(bytes, start, b"obj")?;
    let hdr = std::str::from_utf8(&bytes[start..line_end]).ok()?.trim();
    let mut parts = hdr.split_whitespace();
    let num: u32 = parts.next()?.parse().ok()?;
    let _gen: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((num, line_end + 3))
}

fn find_bytes(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| from + p)
}

fn rfind_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

fn is_leaf_page(dict: &str) -> bool {
    extract_name(dict, "/Type").as_deref() == Some("Page")
}

fn collect_page_ids(
    objects: &BTreeMap<u32, PdfObject>,
    node_id: u32,
    out: &mut Vec<u32>,
    depth: u32,
) {
    if depth > 16 {
        return;
    }
    let Some(obj) = objects.get(&node_id) else {
        return;
    };
    if is_leaf_page(&obj.dict) {
        out.push(node_id);
        return;
    }
    for kid in extract_ref_array(&obj.dict, "/Kids") {
        collect_page_ids(objects, kid, out, depth + 1);
    }
}

fn extract_ref(dict: &str, key: &str) -> Option<u32> {
    let idx = dict.find(key)?;
    let rest = dict[idx + key.len()..].trim_start();
    let mut parts = rest.split_whitespace();
    let num: u32 = parts.next()?.parse().ok()?;
    let _gen: u32 = parts.next()?.parse().ok()?;
    let r = parts.next()?;
    if r.starts_with('R') { Some(num) } else { None }
}

fn extract_ref_array(dict: &str, key: &str) -> Vec<u32> {
    let Some(idx) = dict.find(key) else {
        return Vec::new();
    };
    let rest = dict[idx + key.len()..].trim_start();
    let Some(open) = rest.find('[') else {
        return Vec::new();
    };
    let after = &rest[open + 1..];
    let Some(close) = after.find(']') else {
        return Vec::new();
    };
    let inner = &after[..close];
    let tokens: Vec<&str> = inner.split_whitespace().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 2 < tokens.len() {
        if tokens[i + 2] == "R"
            && let Ok(num) = tokens[i].parse::<u32>()
        {
            out.push(num);
            i += 3;
            continue;
        }
        i += 1;
    }
    out
}

fn extract_contents_refs(dict: &str) -> Vec<u32> {
    let Some(idx) = dict.find("/Contents") else {
        return Vec::new();
    };
    let rest = dict[idx + "/Contents".len()..].trim_start();
    if rest.starts_with('[') {
        extract_ref_array(dict, "/Contents")
    } else {
        extract_ref(dict, "/Contents").into_iter().collect()
    }
}

fn extract_box(dict: &str, key: &str) -> Option<PdfBoxPt> {
    let idx = dict.find(key)?;
    let rest = &dict[idx + key.len()..];
    let open = rest.find('[')?;
    let after = &rest[open + 1..];
    let close = after.find(']')?;
    let nums: Vec<f64> = after[..close]
        .split_whitespace()
        .filter_map(|t| t.parse::<f64>().ok())
        .collect();
    if nums.len() == 4 {
        Some(PdfBoxPt {
            x0: nums[0],
            y0: nums[1],
            x1: nums[2],
            y1: nums[3],
        })
    } else {
        None
    }
}

fn resources_slice<'a>(objects: &'a BTreeMap<u32, PdfObject>, page_dict: &'a str) -> &'a str {
    if let Some(res_id) = extract_ref(page_dict, "/Resources")
        && let Some(robj) = objects.get(&res_id)
    {
        robj.dict.as_str()
    } else {
        page_dict
    }
}

fn subdict_entries<'a>(
    objects: &'a BTreeMap<u32, PdfObject>,
    res_text: &'a str,
    key: &str,
) -> Option<&'a str> {
    if let Some(dict_id) = extract_ref(res_text, key)
        && let Some(obj) = objects.get(&dict_id)
    {
        Some(obj.dict.as_str())
    } else if let Some(idx) = res_text.find(key) {
        let after = &res_text[idx + key.len()..];
        let end = after.find(">>").unwrap_or(after.len());
        Some(&after[..end])
    } else {
        None
    }
}

struct FontCollection {
    names: BTreeMap<String, String>,
    cmaps: BTreeMap<String, BTreeMap<u16, String>>,
    all_embedded: bool,
}

fn tokenize_dict_words(slice: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = slice.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || matches!(b, b'<' | b'>' | b'[' | b']') {
            i += 1;
        } else if b == b'/' {
            let start = i;
            i += 1;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && !matches!(bytes[i], b'/' | b'<' | b'>' | b'[' | b']' | b'(' | b')')
            {
                i += 1;
            }
            out.push(slice[start..i].to_owned());
        } else {
            let start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && !matches!(bytes[i], b'/' | b'<' | b'>' | b'[' | b']' | b'(' | b')')
            {
                i += 1;
            }
            out.push(slice[start..i].to_owned());
        }
    }
    out
}

fn collect_dict_refs(
    objects: &BTreeMap<u32, PdfObject>,
    page_dict: &str,
    key: &str,
) -> Vec<(String, u32)> {
    let mut pairs = Vec::new();
    let res_text = resources_slice(objects, page_dict);
    let Some(slice) = subdict_entries(objects, res_text, key) else {
        return pairs;
    };
    let tokens = tokenize_dict_words(slice);
    let mut i = 0;
    while i < tokens.len() {
        if let Some(name) = tokens[i].strip_prefix('/')
            && i + 3 < tokens.len()
            && tokens[i + 3] == "R"
            && let Ok(obj_id) = tokens[i + 1].parse::<u32>()
        {
            pairs.push((name.to_owned(), obj_id));
            i += 4;
            continue;
        }
        i += 1;
    }
    pairs
}

fn font_has_embedded_file(objects: &BTreeMap<u32, PdfObject>, fobj: &PdfObject) -> bool {
    let fd_id = extract_ref(&fobj.dict, "/FontDescriptor").or_else(|| {
        extract_ref_array(&fobj.dict, "/DescendantFonts")
            .first()
            .and_then(|cid_id| objects.get(cid_id))
            .and_then(|cid_obj| extract_ref(&cid_obj.dict, "/FontDescriptor"))
    });
    fd_id
        .and_then(|id| objects.get(&id))
        .is_some_and(|fd| fd.dict.contains("/FontFile"))
}

fn collect_fonts_and_cmaps(objects: &BTreeMap<u32, PdfObject>, page_dict: &str) -> FontCollection {
    let mut names = BTreeMap::new();
    let mut cmaps = BTreeMap::new();
    let mut all_embedded = true;
    for (font_key, obj_id) in collect_dict_refs(objects, page_dict, "/Font") {
        let Some(fobj) = objects.get(&obj_id) else {
            all_embedded = false;
            continue;
        };
        if let Some(bf) = extract_name(&fobj.dict, "/BaseFont") {
            names.insert(font_key.clone(), bf);
        }
        if !font_has_embedded_file(objects, fobj) {
            all_embedded = false;
        }
        if let Some(tu_id) = extract_ref(&fobj.dict, "/ToUnicode")
            && let Some(tu_obj) = objects.get(&tu_id)
            && let Some(raw) = &tu_obj.stream
            && let Ok(dec) = decode_stream(&tu_obj.dict, raw)
        {
            cmaps.insert(font_key, parse_cmap(&dec));
        }
    }
    FontCollection {
        names,
        cmaps,
        all_embedded,
    }
}

/// Maps page `/ColorSpace` resource names to channel counts (1 = gray, 3 = RGB, 0 = unsupported).
fn collect_colorspaces(
    objects: &BTreeMap<u32, PdfObject>,
    page_dict: &str,
) -> BTreeMap<String, u8> {
    let mut out = BTreeMap::new();
    for (cs_key, obj_id) in collect_dict_refs(objects, page_dict, "/ColorSpace") {
        let channels = objects
            .get(&obj_id)
            .map(|csobj| resolve_cs_channels(objects, &csobj.dict))
            .unwrap_or(0);
        out.insert(cs_key, channels);
    }
    out
}

fn resolve_cs_channels(objects: &BTreeMap<u32, PdfObject>, dict: &str) -> u8 {
    if dict.contains("/DeviceRGB") {
        return 3;
    }
    if dict.contains("/DeviceGray") {
        return 1;
    }
    if let Some(icc_id) = extract_ref(dict, "/ICCBased")
        && let Some(icc) = objects.get(&icc_id)
        && let Some(n) = extract_int(&icc.dict, "/N")
    {
        return match n {
            1 => 1,
            3 => 3,
            _ => 0,
        };
    }
    0
}

fn parse_cmap(bytes: &[u8]) -> BTreeMap<u16, String> {
    let text = String::from_utf8_lossy(bytes);
    let mut map = BTreeMap::new();
    let mut mode = "";
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.ends_with("beginbfchar") {
            mode = "char";
            continue;
        }
        if line.ends_with("beginbfrange") {
            mode = "range";
            continue;
        }
        if line == "endbfchar" || line == "endbfrange" {
            mode = "";
            continue;
        }
        let hexes = extract_angle_hex_tokens(line);
        match mode {
            "char" if hexes.len() >= 2 => {
                if let Some(cid) = parse_hex_u16(&hexes[0]) {
                    map.insert(cid, decode_utf16be_hex(&hexes[1]));
                }
            }
            "range" if hexes.len() >= 3 => {
                if let (Some(start), Some(end)) =
                    (parse_hex_u16(&hexes[0]), parse_hex_u16(&hexes[1]))
                {
                    if line.contains('[') {
                        for (off, dst) in hexes[2..].iter().enumerate() {
                            let cid = start.saturating_add(off as u16);
                            if cid <= end {
                                map.insert(cid, decode_utf16be_hex(dst));
                            }
                        }
                    } else if let Some(mut dst) = parse_hex_u16(&hexes[2]) {
                        for cid in start..=end {
                            if let Some(ch) = char::from_u32(dst as u32) {
                                map.insert(cid, ch.to_string());
                            }
                            dst = dst.saturating_add(1);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    map
}

fn extract_angle_hex_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('<') {
        let after = &rest[open + 1..];
        if let Some(close) = after.find('>') {
            out.push(after[..close].trim().to_owned());
            rest = &after[close + 1..];
        } else {
            break;
        }
    }
    out
}

fn parse_hex_u16(hex: &str) -> Option<u16> {
    u16::from_str_radix(hex.trim(), 16).ok()
}

fn decode_utf16be_hex(hex: &str) -> String {
    let clean: String = hex.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let bytes: Vec<u8> = clean
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .filter_map(|c| {
            let s = std::str::from_utf8(c).ok()?;
            u8::from_str_radix(s, 16).ok()
        })
        .collect();
    let u16s: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&u16s)
}

fn collect_image_xobjects(objects: &BTreeMap<u32, PdfObject>, page_dict: &str) -> BTreeSet<String> {
    let mut images = BTreeSet::new();
    for (key, obj_id) in collect_dict_refs(objects, page_dict, "/XObject") {
        if let Some(xobj) = objects.get(&obj_id)
            && extract_name(&xobj.dict, "/Subtype").as_deref() == Some("Image")
        {
            images.insert(key);
        }
    }
    images
}

fn extract_name(dict: &str, key: &str) -> Option<String> {
    let idx = dict.find(key)?;
    let rest = dict[idx + key.len()..].trim_start();
    let after = rest.strip_prefix('/')?;
    let end = after
        .find(|c: char| c.is_whitespace() || matches!(c, '/' | '>' | '<' | '[' | ']'))
        .unwrap_or(after.len());
    Some(after[..end].to_owned())
}

fn extract_pdf_string(dict: &str, key: &str) -> Option<String> {
    let idx = dict.find(key)?;
    let rest = dict[idx + key.len()..].trim_start();
    if let Some(after) = rest.strip_prefix('(') {
        let mut out = Vec::new();
        let bytes = after.as_bytes();
        let mut i = 0;
        let mut depth = 1u32;
        while i < bytes.len() && depth > 0 {
            let b = bytes[i];
            if b == b'\\' && i + 1 < bytes.len() {
                let (decoded, adv) = decode_literal_escape(bytes, i + 1);
                if let Some(v) = decoded {
                    out.push(v);
                }
                i += 1 + adv;
            } else if b == b'(' {
                depth += 1;
                out.push(b'(');
                i += 1;
            } else if b == b')' {
                depth -= 1;
                if depth == 0 {
                    return Some(decode_raw_text(&out, false));
                }
                out.push(b')');
                i += 1;
            } else {
                out.push(b);
                i += 1;
            }
        }
        None
    } else if rest.starts_with('<') && !rest.starts_with("<<") {
        let (bytes, _) = read_hex_bytes(rest.as_bytes(), 1);
        Some(decode_raw_text(&bytes, true))
    } else {
        None
    }
}

fn collect_alt_texts(objects: &BTreeMap<u32, PdfObject>) -> Vec<String> {
    objects
        .values()
        .filter_map(|o| {
            if o.dict.contains("/Alt") {
                extract_pdf_string(&o.dict, "/Alt")
            } else {
                None
            }
        })
        .collect()
}

fn collect_bookmarks(objects: &BTreeMap<u32, PdfObject>, catalog_dict: &str) -> Vec<String> {
    let mut titles = Vec::new();
    let Some(root_id) = extract_ref(catalog_dict, "/Outlines") else {
        return titles;
    };
    let mut visited = BTreeSet::new();
    if let Some(root) = objects.get(&root_id)
        && let Some(first_id) = extract_ref(&root.dict, "/First")
    {
        walk_outline_siblings(objects, first_id, &mut visited, &mut titles);
    }
    titles
}

fn walk_outline_siblings(
    objects: &BTreeMap<u32, PdfObject>,
    start_id: u32,
    visited: &mut BTreeSet<u32>,
    out: &mut Vec<String>,
) {
    let mut cur = Some(start_id);
    while let Some(id) = cur {
        if !visited.insert(id) {
            break;
        }
        let Some(obj) = objects.get(&id) else {
            break;
        };
        if let Some(title) = extract_pdf_string(&obj.dict, "/Title") {
            out.push(title);
        }
        if let Some(child_id) = extract_ref(&obj.dict, "/First") {
            walk_outline_siblings(objects, child_id, visited, out);
        }
        cur = extract_ref(&obj.dict, "/Next");
    }
}

fn collect_page_labels(objects: &BTreeMap<u32, PdfObject>, catalog_dict: &str) -> Vec<String> {
    let mut labels = Vec::new();
    let Some(pl_id) = extract_ref(catalog_dict, "/PageLabels") else {
        return labels;
    };
    let Some(pl_obj) = objects.get(&pl_id) else {
        return labels;
    };
    let Some(idx) = pl_obj.dict.find("/Nums") else {
        return labels;
    };
    let rest = &pl_obj.dict[idx + 5..];
    let Some(open) = rest.find('[') else {
        return labels;
    };
    let inner = &rest[open + 1..];
    let Some(close) = find_matching_bracket(inner) else {
        return labels;
    };
    let nums_slice = &inner[..close];
    if nums_slice.contains("<<") {
        let mut slice = nums_slice;
        while let Some(dstart) = slice.find("<<") {
            let prefix_num = slice[..dstart].trim();
            let Some(dend) = slice[dstart + 2..].find(">>") else {
                break;
            };
            let dict_body = &slice[dstart + 2..dstart + 2 + dend];
            labels.push(format_page_label_entry(prefix_num, dict_body));
            slice = &slice[dstart + 2 + dend + 2..];
        }
    } else {
        let toks: Vec<&str> = nums_slice.split_whitespace().collect();
        let mut i = 0;
        while i + 3 < toks.len() {
            if toks[i + 3] == "R"
                && let Ok(obj_id) = toks[i + 1].parse::<u32>()
                && let Some(lobj) = objects.get(&obj_id)
            {
                labels.push(format_page_label_entry(toks[i], &lobj.dict));
                i += 4;
                continue;
            }
            i += 1;
        }
    }
    labels
}

fn find_matching_bracket(s: &str) -> Option<usize> {
    let mut depth = 1u32;
    for (i, ch) in s.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn format_page_label_entry(prefix_num: &str, dict_body: &str) -> String {
    let style = extract_name(dict_body, "/S").unwrap_or_default();
    let lbl_prefix = extract_pdf_string(dict_body, "/P").unwrap_or_default();
    let start_val = extract_int(dict_body, "/St")
        .map(|n| format!(":{n}"))
        .unwrap_or_default();
    format!("{prefix_num}:{style}:{lbl_prefix}{start_val}")
}

fn decode_stream(dict: &str, raw: &[u8]) -> Result<Vec<u8>, String> {
    if dict.contains("/FlateDecode") {
        let mut decoder = ZlibDecoder::new(raw);
        let mut out = Vec::new();
        decoder
            .read_to_end(&mut out)
            .map_err(|e| format!("zlib decode failed: {e}"))?;
        Ok(out)
    } else if dict.contains("/Filter") {
        Err("unsupported PDF stream filter".to_owned())
    } else {
        Ok(raw.to_vec())
    }
}

#[derive(Clone, Debug)]
enum Token {
    Word(String),
    Bytes { raw: Vec<u8>, is_hex: bool },
    Array(Vec<Token>),
}

fn tokenize_stream(bytes: &[u8]) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
        } else if b == b'%' {
            while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                i += 1;
            }
        } else if b == b'(' {
            let (raw, next) = read_literal_bytes(bytes, i + 1);
            tokens.push(Token::Bytes { raw, is_hex: false });
            i = next;
        } else if b == b'<' && bytes.get(i + 1) == Some(&b'<') {
            tokens.push(Token::Word("<<".to_owned()));
            i += 2;
        } else if b == b'>' && bytes.get(i + 1) == Some(&b'>') {
            tokens.push(Token::Word(">>".to_owned()));
            i += 2;
        } else if b == b'<' {
            let (raw, next) = read_hex_bytes(bytes, i + 1);
            tokens.push(Token::Bytes { raw, is_hex: true });
            i = next;
        } else if b == b'[' {
            let (arr, next) = read_array_tokens(bytes, i + 1);
            tokens.push(Token::Array(arr));
            i = next;
        } else if b == b'/' {
            // In PDF content streams `/` always begins a name token without needing leading space.
            let start = i;
            i += 1;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && !matches!(
                    bytes[i],
                    b'/' | b'(' | b')' | b'[' | b']' | b'%' | b'<' | b'>'
                )
            {
                i += 1;
            }
            tokens.push(Token::Word(
                String::from_utf8_lossy(&bytes[start..i]).into_owned(),
            ));
        } else {
            let start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && !matches!(
                    bytes[i],
                    b'/' | b'(' | b')' | b'[' | b']' | b'%' | b'<' | b'>'
                )
            {
                i += 1;
            }
            if i > start {
                tokens.push(Token::Word(
                    String::from_utf8_lossy(&bytes[start..i]).into_owned(),
                ));
            } else {
                i += 1;
            }
        }
    }
    tokens
}

fn read_hex_bytes(bytes: &[u8], mut i: usize) -> (Vec<u8>, usize) {
    let mut nibbles = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        i += 1;
        if b == b'>' {
            break;
        }
        if b.is_ascii_whitespace() {
            continue;
        }
        if let Some(v) = (b as char).to_digit(16) {
            nibbles.push(v as u8);
        }
    }
    if nibbles.len() % 2 == 1 {
        nibbles.push(0);
    }
    let decoded = nibbles
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| (c[0] << 4) | c[1])
        .collect();
    (decoded, i)
}

fn decode_raw_text(raw: &[u8], is_hex: bool) -> String {
    if (is_hex || raw.starts_with(&[0xFE, 0xFF])) && raw.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = raw[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(raw).into_owned()
    }
}

fn decode_literal_escape(bytes: &[u8], idx: usize) -> (Option<u8>, usize) {
    if idx >= bytes.len() {
        return (None, 0);
    }
    let n = bytes[idx];
    match n {
        b'n' => (Some(b'\n'), 1),
        b'r' => (Some(b'\r'), 1),
        b't' => (Some(b'\t'), 1),
        b'b' => (Some(0x08), 1),
        b'f' => (Some(0x0C), 1),
        b'\r' => {
            if bytes.get(idx + 1) == Some(&b'\n') {
                (None, 2)
            } else {
                (None, 1)
            }
        }
        b'\n' => (None, 1),
        b'0'..=b'7' => {
            let mut val = (n - b'0') as u16;
            let mut used = 1usize;
            while used < 3 && idx + used < bytes.len() {
                let d = bytes[idx + used];
                if (b'0'..=b'7').contains(&d) {
                    val = val * 8 + (d - b'0') as u16;
                    used += 1;
                } else {
                    break;
                }
            }
            (Some((val & 0xFF) as u8), used)
        }
        _ => (Some(n), 1),
    }
}

fn read_literal_bytes(bytes: &[u8], mut i: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    let mut depth = 1u32;
    while i < bytes.len() && depth > 0 {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            let (decoded, adv) = decode_literal_escape(bytes, i + 1);
            if let Some(v) = decoded {
                out.push(v);
            }
            i += 1 + adv;
        } else if b == b'(' {
            depth += 1;
            out.push(b'(');
            i += 1;
        } else if b == b')' {
            depth -= 1;
            if depth > 0 {
                out.push(b')');
            }
            i += 1;
        } else {
            out.push(b);
            i += 1;
        }
    }
    (out, i)
}

fn read_array_tokens(bytes: &[u8], mut i: usize) -> (Vec<Token>, usize) {
    let mut arr = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
        } else if b == b']' {
            return (arr, i + 1);
        } else if b == b'(' {
            let (raw, next) = read_literal_bytes(bytes, i + 1);
            arr.push(Token::Bytes { raw, is_hex: false });
            i = next;
        } else if b == b'<' && bytes.get(i + 1) != Some(&b'<') {
            let (raw, next) = read_hex_bytes(bytes, i + 1);
            arr.push(Token::Bytes { raw, is_hex: true });
            i = next;
        } else {
            let start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && !matches!(bytes[i], b'/' | b'(' | b')' | b'[' | b']' | b'<' | b'>')
            {
                i += 1;
            }
            if i > start {
                arr.push(Token::Word(
                    String::from_utf8_lossy(&bytes[start..i]).into_owned(),
                ));
            } else {
                i += 1;
            }
        }
    }
    (arr, i)
}

fn decode_text_bytes(
    raw: &[u8],
    is_hex: bool,
    font_key: &str,
    font_cmaps: &BTreeMap<String, BTreeMap<u16, String>>,
) -> String {
    if let Some(cmap) = font_cmaps.get(font_key)
        && raw.len().is_multiple_of(2)
    {
        let mut out = String::new();
        for pair in raw.as_chunks::<2>().0 {
            let cid = u16::from_be_bytes([pair[0], pair[1]]);
            if let Some(s) = cmap.get(&cid) {
                out.push_str(s);
            } else if cid != 0 {
                out.push('\u{FFFD}');
            }
        }
        return out;
    }
    decode_raw_text(raw, is_hex)
}

fn mul_matrix(m: [f64; 6], ctm: [f64; 6]) -> [f64; 6] {
    [
        m[0] * ctm[0] + m[1] * ctm[2],
        m[0] * ctm[1] + m[1] * ctm[3],
        m[2] * ctm[0] + m[3] * ctm[2],
        m[2] * ctm[1] + m[3] * ctm[3],
        m[4] * ctm[0] + m[5] * ctm[2] + ctm[4],
        m[4] * ctm[1] + m[5] * ctm[3] + ctm[5],
    ]
}

fn transform_pt(m: [f64; 6], x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

#[derive(Clone, Debug)]
struct GraphicsState {
    ctm: [f64; 6],
    fill_rgb: [f64; 3],
    stroke_rgb: [f64; 3],
    fill_cs_channels: u8,
    stroke_cs_channels: u8,
    line_width_pt: f64,
    dash_array: Vec<f64>,
}

struct ParsedStream {
    spans: Vec<PdfTextSpan>,
    lines: Vec<PdfLineSegment>,
    rects: Vec<PdfRect>,
    colors: Vec<[f64; 3]>,
    color_uses: Vec<([f64; 3], f64, f64)>,
    complete: bool,
}

struct Subpath {
    pts: Vec<(f64, f64)>,
    has_curve: bool,
    closed: bool,
}

fn subpath_axis_rect(sp: &Subpath) -> Option<(f64, f64, f64, f64)> {
    let min_x = sp.pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let max_x = sp.pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let min_y = sp.pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let max_y = sp.pts.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    if sp.has_curve
        && sp.closed
        && sp.pts.len() >= 4
        && (max_x - min_x) > 4.0
        && (max_y - min_y) > 4.0
        && is_convex_polygon(&sp.pts)
    {
        return Some((min_x, min_y, max_x - min_x, max_y - min_y));
    }
    let verts = if sp.pts.len() == 5
        && (sp.pts[0].0 - sp.pts[4].0).abs() < 0.05
        && (sp.pts[0].1 - sp.pts[4].1).abs() < 0.05
    {
        &sp.pts[..4]
    } else if sp.pts.len() == 4 {
        &sp.pts[..]
    } else {
        return None;
    };
    let eps = 0.05;
    for i in 0..4 {
        let a = verts[i];
        let b = verts[(i + 1) % 4];
        let same_x = (a.0 - b.0).abs() < eps;
        let same_y = (a.1 - b.1).abs() < eps;
        if same_x == same_y {
            return None;
        }
    }
    Some((min_x, min_y, max_x - min_x, max_y - min_y))
}

fn is_convex_polygon(pts: &[(f64, f64)]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut sign = 0i8;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let c = pts[(i + 2) % n];
        let cross = (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0);
        if cross.abs() <= 0.1 {
            continue;
        }
        let s = if cross > 0.0 { 1 } else { -1 };
        if sign == 0 {
            sign = s;
        } else if sign != s {
            return false;
        }
    }
    sign != 0
}

fn parse_content_stream(
    bytes: &[u8],
    image_xobjects: &BTreeSet<String>,
    font_cmaps: &BTreeMap<String, BTreeMap<u16, String>>,
    color_spaces: &BTreeMap<String, u8>,
) -> ParsedStream {
    let tokens = tokenize_stream(bytes);
    let mut spans = Vec::new();
    let mut lines = Vec::new();
    let mut rects = Vec::new();
    let mut colors = Vec::new();
    let mut color_uses = Vec::new();

    let mut stack: Vec<Token> = Vec::new();
    let mut gstack: Vec<GraphicsState> = Vec::new();
    let mut ctm: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut in_text = false;
    let mut tm: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut text_leading = 0.0f64;
    let mut font_key = String::new();
    let mut font_pt = 10.0f64;
    let mut fill_rgb = [0.0, 0.0, 0.0];
    let mut stroke_rgb = [0.0, 0.0, 0.0];
    let mut fill_cs_channels: u8 = 0;
    let mut stroke_cs_channels: u8 = 0;
    let mut line_width_pt = 1.0f64;
    let mut dash_array: Vec<f64> = Vec::new();
    let mut cur_pt: Option<(f64, f64)> = None;
    let mut cur_subpath = Subpath {
        pts: Vec::new(),
        has_curve: false,
        closed: false,
    };
    let mut pending_subpaths: Vec<Subpath> = Vec::new();
    let mut pending_lines: Vec<(f64, f64, f64, f64)> = Vec::new();
    let mut pending_rects: Vec<(f64, f64, f64, f64)> = Vec::new();
    let mut saw_unparsed_xobject = false;
    let mut has_unsupported_ops = false;

    let pop_f64 = |st: &mut Vec<Token>| -> Option<f64> {
        match st.pop()? {
            Token::Word(w) => w.parse::<f64>().ok(),
            _ => None,
        }
    };

    let current_text_pos_and_pt = |ctm: [f64; 6], tm: [f64; 6], raw_pt: f64| -> (f64, f64, f64) {
        let rm = mul_matrix(tm, ctm);
        let scale = rm[2].hypot(rm[3]).max(0.01);
        (rm[4], rm[5], raw_pt * scale)
    };

    for tok in tokens {
        let Token::Word(op) = &tok else {
            stack.push(tok);
            continue;
        };
        match op.as_str() {
            "q" => {
                gstack.push(GraphicsState {
                    ctm,
                    fill_rgb,
                    stroke_rgb,
                    fill_cs_channels,
                    stroke_cs_channels,
                    line_width_pt,
                    dash_array: dash_array.clone(),
                });
                stack.clear();
            }
            "Q" => {
                if let Some(prev) = gstack.pop() {
                    ctm = prev.ctm;
                    fill_rgb = prev.fill_rgb;
                    stroke_rgb = prev.stroke_rgb;
                    fill_cs_channels = prev.fill_cs_channels;
                    stroke_cs_channels = prev.stroke_cs_channels;
                    line_width_pt = prev.line_width_pt;
                    dash_array = prev.dash_array;
                }
                stack.clear();
            }
            "w" => {
                if let Some(w) = pop_f64(&mut stack) {
                    line_width_pt = w;
                }
                stack.clear();
            }
            "d" => {
                let _phase = pop_f64(&mut stack);
                if let Some(Token::Array(arr)) = stack.pop() {
                    dash_array = arr
                        .into_iter()
                        .filter_map(|t| match t {
                            Token::Word(w) => w.parse::<f64>().ok(),
                            _ => None,
                        })
                        .collect();
                }
                stack.clear();
            }
            "cm" => {
                if let (Some(f), Some(e), Some(d), Some(c), Some(b), Some(a)) = (
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                ) {
                    ctm = mul_matrix([a, b, c, d, e, f], ctm);
                }
                stack.clear();
            }
            "Do" => {
                let is_image = matches!(
                    stack.last(),
                    Some(Token::Word(name)) if image_xobjects.contains(name.trim_start_matches('/'))
                );
                if !is_image {
                    saw_unparsed_xobject = true;
                }
                stack.clear();
            }
            "k" | "K" => {
                has_unsupported_ops = true;
                stack.clear();
            }
            "cs" | "CS" => {
                let channels = match stack.pop() {
                    Some(Token::Word(name)) => {
                        let key = name.trim_start_matches('/');
                        match key {
                            "DeviceGray" => 1,
                            "DeviceRGB" => 3,
                            _ => color_spaces.get(key).copied().unwrap_or(0),
                        }
                    }
                    _ => 0,
                };
                if channels == 0 {
                    has_unsupported_ops = true;
                } else if op == "cs" {
                    fill_cs_channels = channels;
                } else {
                    stroke_cs_channels = channels;
                }
                stack.clear();
            }
            "sc" | "scn" => {
                match fill_cs_channels {
                    1 => {
                        if let Some(g) = pop_f64(&mut stack) {
                            fill_rgb = [g, g, g];
                            colors.push(fill_rgb);
                        }
                    }
                    3 => {
                        if let (Some(b), Some(g), Some(r)) = (
                            pop_f64(&mut stack),
                            pop_f64(&mut stack),
                            pop_f64(&mut stack),
                        ) {
                            fill_rgb = [r, g, b];
                            colors.push(fill_rgb);
                        }
                    }
                    _ => has_unsupported_ops = true,
                }
                stack.clear();
            }
            "SC" | "SCN" => {
                match stroke_cs_channels {
                    1 => {
                        if let Some(g) = pop_f64(&mut stack) {
                            stroke_rgb = [g, g, g];
                            colors.push(stroke_rgb);
                        }
                    }
                    3 => {
                        if let (Some(b), Some(g), Some(r)) = (
                            pop_f64(&mut stack),
                            pop_f64(&mut stack),
                            pop_f64(&mut stack),
                        ) {
                            stroke_rgb = [r, g, b];
                            colors.push(stroke_rgb);
                        }
                    }
                    _ => has_unsupported_ops = true,
                }
                stack.clear();
            }
            "BT" => {
                in_text = true;
                tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                stack.clear();
            }
            "ET" => {
                in_text = false;
                stack.clear();
            }
            "Tf" => {
                if let Some(sz) = pop_f64(&mut stack)
                    && let Some(Token::Word(f)) = stack.pop()
                {
                    font_key = f.trim_start_matches('/').to_owned();
                    font_pt = sz;
                }
                stack.clear();
            }
            "TL" => {
                if let Some(tl) = pop_f64(&mut stack) {
                    text_leading = tl;
                }
                stack.clear();
            }
            "Tm" => {
                if let (Some(f), Some(e), Some(d), Some(c), Some(b), Some(a)) = (
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                ) {
                    tm = [a, b, c, d, e, f];
                }
                stack.clear();
            }
            "Td" => {
                if let (Some(dy), Some(dx)) = (pop_f64(&mut stack), pop_f64(&mut stack)) {
                    tm = mul_matrix([1.0, 0.0, 0.0, 1.0, dx, dy], tm);
                }
                stack.clear();
            }
            "TD" => {
                if let (Some(dy), Some(dx)) = (pop_f64(&mut stack), pop_f64(&mut stack)) {
                    text_leading = -dy;
                    tm = mul_matrix([1.0, 0.0, 0.0, 1.0, dx, dy], tm);
                }
                stack.clear();
            }
            "T*" => {
                tm = mul_matrix([1.0, 0.0, 0.0, 1.0, 0.0, -text_leading], tm);
                stack.clear();
            }
            "rg" => {
                if let (Some(b), Some(g), Some(r)) = (
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                ) {
                    fill_rgb = [r, g, b];
                    colors.push(fill_rgb);
                }
                stack.clear();
            }
            "RG" => {
                if let (Some(b), Some(g), Some(r)) = (
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                ) {
                    stroke_rgb = [r, g, b];
                    colors.push(stroke_rgb);
                }
                stack.clear();
            }
            "g" => {
                if let Some(gray) = pop_f64(&mut stack) {
                    fill_rgb = [gray, gray, gray];
                    colors.push(fill_rgb);
                }
                stack.clear();
            }
            "G" => {
                if let Some(gray) = pop_f64(&mut stack) {
                    stroke_rgb = [gray, gray, gray];
                    colors.push(stroke_rgb);
                }
                stack.clear();
            }
            "Tj" => {
                if in_text && let Some(Token::Bytes { raw, is_hex }) = stack.pop() {
                    let text = decode_text_bytes(&raw, is_hex, &font_key, font_cmaps);
                    let (x_pt, y_pt, eff_pt) = current_text_pos_and_pt(ctm, tm, font_pt);
                    color_uses.push((fill_rgb, x_pt, y_pt));
                    spans.push(PdfTextSpan {
                        text,
                        x_pt,
                        y_pt,
                        font_key: font_key.clone(),
                        font_pt: eff_pt,
                        fill_rgb,
                    });
                }
                stack.clear();
            }
            "'" => {
                if in_text && let Some(Token::Bytes { raw, is_hex }) = stack.pop() {
                    let text = decode_text_bytes(&raw, is_hex, &font_key, font_cmaps);
                    tm = mul_matrix([1.0, 0.0, 0.0, 1.0, 0.0, -text_leading], tm);
                    let (x_pt, y_pt, eff_pt) = current_text_pos_and_pt(ctm, tm, font_pt);
                    color_uses.push((fill_rgb, x_pt, y_pt));
                    spans.push(PdfTextSpan {
                        text,
                        x_pt,
                        y_pt,
                        font_key: font_key.clone(),
                        font_pt: eff_pt,
                        fill_rgb,
                    });
                }
                stack.clear();
            }
            "\"" => {
                if in_text && let Some(Token::Bytes { raw, is_hex }) = stack.pop() {
                    let _ac = pop_f64(&mut stack);
                    let _aw = pop_f64(&mut stack);
                    let text = decode_text_bytes(&raw, is_hex, &font_key, font_cmaps);
                    tm = mul_matrix([1.0, 0.0, 0.0, 1.0, 0.0, -text_leading], tm);
                    let (x_pt, y_pt, eff_pt) = current_text_pos_and_pt(ctm, tm, font_pt);
                    color_uses.push((fill_rgb, x_pt, y_pt));
                    spans.push(PdfTextSpan {
                        text,
                        x_pt,
                        y_pt,
                        font_key: font_key.clone(),
                        font_pt: eff_pt,
                        fill_rgb,
                    });
                }
                stack.clear();
            }
            "TJ" => {
                if in_text && let Some(Token::Array(arr)) = stack.pop() {
                    let mut text = String::new();
                    for item in arr {
                        if let Token::Bytes { raw, is_hex } = item {
                            text.push_str(&decode_text_bytes(&raw, is_hex, &font_key, font_cmaps));
                        }
                    }
                    let (x_pt, y_pt, eff_pt) = current_text_pos_and_pt(ctm, tm, font_pt);
                    color_uses.push((fill_rgb, x_pt, y_pt));
                    spans.push(PdfTextSpan {
                        text,
                        x_pt,
                        y_pt,
                        font_key: font_key.clone(),
                        font_pt: eff_pt,
                        fill_rgb,
                    });
                }
                stack.clear();
            }
            "m" => {
                if let (Some(y), Some(x)) = (pop_f64(&mut stack), pop_f64(&mut stack)) {
                    if !cur_subpath.pts.is_empty() {
                        pending_subpaths.push(std::mem::replace(
                            &mut cur_subpath,
                            Subpath {
                                pts: Vec::new(),
                                has_curve: false,
                                closed: false,
                            },
                        ));
                    }
                    let pt = transform_pt(ctm, x, y);
                    cur_subpath.pts.push(pt);
                    cur_pt = Some(pt);
                }
                stack.clear();
            }
            "l" => {
                if let (Some(y1), Some(x1)) = (pop_f64(&mut stack), pop_f64(&mut stack)) {
                    let p1 = transform_pt(ctm, x1, y1);
                    if let Some((x0, y0)) = cur_pt {
                        pending_lines.push((x0, y0, p1.0, p1.1));
                    }
                    cur_subpath.pts.push(p1);
                    cur_pt = Some(p1);
                }
                stack.clear();
            }
            "c" => {
                if let (Some(y3), Some(x3), Some(_), Some(_), Some(_), Some(_)) = (
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                ) {
                    let p3 = transform_pt(ctm, x3, y3);
                    cur_subpath.has_curve = true;
                    cur_subpath.pts.push(p3);
                    cur_pt = Some(p3);
                }
                stack.clear();
            }
            "v" | "y" => {
                if let (Some(y3), Some(x3), Some(_), Some(_)) = (
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                ) {
                    let p3 = transform_pt(ctm, x3, y3);
                    cur_subpath.has_curve = true;
                    cur_subpath.pts.push(p3);
                    cur_pt = Some(p3);
                }
                stack.clear();
            }
            "h" => {
                if let (Some(&first), Some(last)) = (cur_subpath.pts.first(), cur_pt) {
                    if (first.0 - last.0).abs() > 0.01 || (first.1 - last.1).abs() > 0.01 {
                        pending_lines.push((last.0, last.1, first.0, first.1));
                    }
                    cur_subpath.closed = true;
                    cur_pt = Some(first);
                }
                stack.clear();
            }
            "re" => {
                if let (Some(h), Some(w), Some(y), Some(x)) = (
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                    pop_f64(&mut stack),
                ) {
                    let (x0, y0) = transform_pt(ctm, x, y);
                    let (x1, y1) = transform_pt(ctm, x + w, y + h);
                    pending_rects.push((x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()));
                }
                stack.clear();
            }
            "S" | "s" => {
                let eff_width_pt = line_width_pt * ctm[0].hypot(ctm[1]).max(0.01);
                for (x0, y0, x1, y1) in pending_lines.drain(..) {
                    color_uses.push((stroke_rgb, (x0 + x1) * 0.5, (y0 + y1) * 0.5));
                    lines.push(PdfLineSegment {
                        x0_pt: x0,
                        y0_pt: y0,
                        x1_pt: x1,
                        y1_pt: y1,
                        stroke_rgb,
                        width_pt: eff_width_pt,
                        dash: dash_array.clone(),
                    });
                }
                for (x, y, _w, _h) in pending_rects.drain(..) {
                    color_uses.push((stroke_rgb, x, y));
                }
                for sp in pending_subpaths.drain(..) {
                    if let Some(&(x, y)) = sp.pts.first() {
                        color_uses.push((stroke_rgb, x, y));
                    }
                }
                if let Some(&(x, y)) = cur_subpath.pts.first() {
                    color_uses.push((stroke_rgb, x, y));
                }
                cur_subpath.pts.clear();
                cur_subpath.has_curve = false;
                cur_subpath.closed = false;
                cur_pt = None;
                stack.clear();
            }
            "f" | "F" | "f*" | "B" | "B*" => {
                if !cur_subpath.pts.is_empty() {
                    pending_subpaths.push(std::mem::replace(
                        &mut cur_subpath,
                        Subpath {
                            pts: Vec::new(),
                            has_curve: false,
                            closed: false,
                        },
                    ));
                }
                for (x, y, w, h) in pending_rects.drain(..) {
                    color_uses.push((fill_rgb, x + w * 0.5, y + h * 0.5));
                    if op.starts_with('B') {
                        color_uses.push((stroke_rgb, x, y));
                    }
                    rects.push(PdfRect {
                        x_pt: x,
                        y_pt: y,
                        w_pt: w,
                        h_pt: h,
                        fill_rgb: Some(fill_rgb),
                    });
                }
                for sp in pending_subpaths.drain(..) {
                    if let Some((x, y, w, h)) = subpath_axis_rect(&sp) {
                        color_uses.push((fill_rgb, x + w * 0.5, y + h * 0.5));
                        if op.starts_with('B') {
                            color_uses.push((stroke_rgb, x, y));
                        }
                        rects.push(PdfRect {
                            x_pt: x,
                            y_pt: y,
                            w_pt: w,
                            h_pt: h,
                            fill_rgb: Some(fill_rgb),
                        });
                    } else if let Some(&(x, y)) = sp.pts.first() {
                        color_uses.push((fill_rgb, x, y));
                        if op.starts_with('B') {
                            color_uses.push((stroke_rgb, x, y));
                        }
                    }
                }
                if op.starts_with('B') {
                    let eff_width_pt = line_width_pt * ctm[0].hypot(ctm[1]).max(0.01);
                    for (x0, y0, x1, y1) in pending_lines.drain(..) {
                        color_uses.push((stroke_rgb, (x0 + x1) * 0.5, (y0 + y1) * 0.5));
                        lines.push(PdfLineSegment {
                            x0_pt: x0,
                            y0_pt: y0,
                            x1_pt: x1,
                            y1_pt: y1,
                            stroke_rgb,
                            width_pt: eff_width_pt,
                            dash: dash_array.clone(),
                        });
                    }
                } else {
                    pending_lines.clear();
                }
                cur_pt = None;
                stack.clear();
            }
            "n" => {
                pending_lines.clear();
                pending_rects.clear();
                cur_subpath.pts.clear();
                cur_subpath.has_curve = false;
                cur_subpath.closed = false;
                pending_subpaths.clear();
                cur_pt = None;
                stack.clear();
            }
            _ => {
                stack.push(tok);
            }
        }
    }

    // Form/unknown XObjects via `Do` or non-sRGB colour operators hide content from inline inspection.
    let complete = !has_unsupported_ops && !saw_unparsed_xobject;
    ParsedStream {
        spans,
        lines,
        rects,
        colors,
        color_uses,
        complete,
    }
}
