use serde_json::Value;

const LIMIT: usize = 2;

fn markup(text: &str) -> bool {
    let source = text.to_ascii_lowercase();
    source.contains("<svg") || source.contains("viewbox=")
        || source.matches("stroke-").count() >= 2
        || source.matches("</").count() >= 4
}

fn window(text: &str, terms: &[String], width: usize) -> (usize, usize) {
    // Character positions keep the preview aligned with the read command.
    let mut lower = String::new();
    let mut positions = Vec::new();
    for (index, ch) in text.chars().enumerate() {
        for folded in ch.to_lowercase() {
            lower.push(folded);
            positions.resize(lower.len(), index);
        }
    }
    let mut hits = Vec::new();
    for (i, term) in terms.iter().enumerate() {
        for (byte, _) in lower.match_indices(term).take(16) {
            hits.push((positions[byte], i));
        }
    }
    hits.sort_unstable();
    let len = text.chars().count();
    let mut best = (0, 0);
    for &(at, _) in &hits {
        let start = at.saturating_sub(width / 4).min(len.saturating_sub(width));
        let mask = hits.iter().filter(|(p, _)| *p >= start && *p < start + width)
            .fold(0u32, |acc, (_, i)| acc | (1 << i));
        if mask.count_ones() as usize > best.0 {
            best = (mask.count_ones() as usize, start);
        }
    }
    best
}

pub fn compact(result: &mut Value, query: &str, lexical: bool) {
    let Some(rows) = result["results"].as_array_mut() else { return };
    let mut terms: Vec<_> = query.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '%').to_lowercase())
        .filter(|s| s.chars().count() >= 3 || s.chars().any(|c| c.is_numeric()))
        .take(16).collect();
    terms.sort();
    terms.dedup();
    let mut ranked = Vec::new();
    for (rank, row) in rows.drain(..).enumerate() {
        let text = row["chunks"][0]["text"].as_str().unwrap_or("");
        let noise = markup(text) && !markup(query);
        let (body_hits, _) = window(text, &terms, 420);
        let title = row["title"].as_str().unwrap_or("").to_lowercase();
        let hits = body_hits.max(terms.iter().filter(|term| title.contains(term.as_str())).count());
        // Keep the server order for ties. Evidence in a later excerpt may
        // be stronger even when it belongs to the same document.
        let priority = rank as i32 - 2 * hits.min(5) as i32 + if noise { 60 } else { 0 };
        ranked.push((priority, hits, row));
    }
    ranked.sort_by_key(|r| r.0);
    let mut seen = std::collections::HashSet::new();
    let mut best_hits = 0;
    let mut first_score = None;
    for (priority, hits, mut row) in ranked {
        if rows.len() == LIMIT { break }
        if !seen.insert(row["id"].clone()) { continue }
        let score = row["score"].as_f64();
        if !rows.is_empty() {
            if priority >= 40 || (best_hits >= 2 && hits < 2 && row["chunks"][0]["text"].is_string()) { continue }
            if !lexical && hits == 0 && first_score.zip(score).is_some_and(|(a,b): (f64,f64)| a <= 1.0 && a-b > 0.055) { continue }
        } else {
            first_score = score;
            best_hits = hits;
        }
        let width = if rows.is_empty() {420} else {225};
        if let Some(chunks) = row["chunks"].as_array_mut() {
            chunks.truncate(1);
            if let Some(chunk) = chunks.first_mut() {
                let text = chunk["text"].as_str().unwrap_or("");
                let (_, start) = window(text, &terms, width);
                let mut excerpt: String = text.chars().skip(start).take(width).collect();
                if start > 0 { excerpt.insert(0, '…'); }
                if start + width < text.chars().count() { excerpt.push('…'); }
                if chunk["field"] == "body" {
                    if let Some(pos) = chunk["start"].as_u64() {
                        excerpt = format!("[--offset {}] {}", pos + start as u64, excerpt);
                    }
                }
                chunk["text"] = Value::String(excerpt);
            }
        }
        rows.push(row);
    }
}
