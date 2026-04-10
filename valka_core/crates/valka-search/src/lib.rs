//! valka-search — full-text search engine.
//! Boyer-Moore-Horspool algorithm: O(n/m) average case.
//! Case-insensitive, returns byte offsets + snippets.

#[derive(Debug, Clone)]
pub struct SearchMatch {
    pub byte_offset: usize,
    pub byte_len:    usize,
    pub line:        usize,  // 1-based line number
    pub column:      usize,  // 1-based character column
    pub snippet:     String,
}

pub struct SearchIndex {
    text_lower: String,
    text_orig:  String,
    /// Line start positions (byte offsets).
    line_starts: Vec<usize>,
}

impl SearchIndex {
    pub fn build(text: &str) -> Self {
        let text_lower = text.to_ascii_lowercase();
        let text_orig  = text.to_string();
        let mut line_starts = vec![0usize];
        for (i, &b) in text.as_bytes().iter().enumerate() {
            if b == b'\n' { line_starts.push(i + 1); }
        }
        SearchIndex { text_lower, text_orig, line_starts }
    }

    /// Find all occurrences of `query` (case-insensitive).
    pub fn find(&self, query: &str) -> Vec<SearchMatch> {
        if query.is_empty() { return Vec::new(); }
        let pattern = query.to_ascii_lowercase();
        let text    = self.text_lower.as_bytes();
        let pat     = pattern.as_bytes();
        if pat.len() > text.len() { return Vec::new(); }

        // Build bad-character table.
        let mut shift = [pat.len(); 256];
        for i in 0..pat.len().saturating_sub(1) {
            shift[pat[i] as usize] = pat.len() - 1 - i;
        }

        let mut results = Vec::new();
        let mut i = pat.len().saturating_sub(1);

        while i < text.len() {
            let mut j = pat.len().saturating_sub(1);
            let mut k = i;
            loop {
                if text[k] != pat[j] { break; }
                if j == 0 {
                    let offset = k;
                    let (line, col) = self.line_col(offset);
                    let snippet = self.snippet(offset, pat.len());
                    results.push(SearchMatch {
                        byte_offset: offset,
                        byte_len:    pat.len(),
                        line, column: col,
                        snippet,
                    });
                    break;
                }
                j -= 1;
                if k == 0 { break; }
                k -= 1;
            }
            i = i.saturating_add(shift[text[i] as usize]);
        }
        results
    }

    pub fn find_limited(&self, query: &str, limit: usize) -> Vec<SearchMatch> {
        let mut r = self.find(query); r.truncate(limit); r
    }

    pub fn contains(&self, query: &str) -> bool { !self.find_limited(query, 1).is_empty() }

    fn line_col(&self, byte_off: usize) -> (usize, usize) {
        let line_idx = self.line_starts.partition_point(|&s| s <= byte_off).saturating_sub(1);
        let line_start = self.line_starts.get(line_idx).copied().unwrap_or(0);
        let col = self.text_orig[line_start..byte_off].chars().count() + 1;
        (line_idx + 1, col)
    }

    fn snippet(&self, offset: usize, len: usize) -> String {
        let before = 40usize;
        let after  = 40usize;
        let start  = snap_start(&self.text_orig, offset.saturating_sub(before));
        let end    = snap_end(&self.text_orig, (offset + len + after).min(self.text_orig.len()));
        self.text_orig[start..end].to_string()
    }
}

fn snap_start(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) { i -= 1; }
    i
}
fn snap_end(s: &str, mut i: usize) -> usize {
    while i < s.len() && !s.is_char_boundary(i) { i += 1; }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn basic_find() {
        let idx = SearchIndex::build("The quick brown fox jumps over the lazy dog");
        let m = idx.find("fox");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].byte_offset, 16);
    }
    #[test] fn case_insensitive() {
        let idx = SearchIndex::build("VALKA valka Valka");
        assert_eq!(idx.find("valka").len(), 3);
    }
    #[test] fn not_found() {
        let idx = SearchIndex::build("hello world");
        assert!(idx.find("xyz").is_empty());
    }
    #[test] fn multiple_matches() {
        let idx = SearchIndex::build("the cat sat on the mat with the bat");
        assert_eq!(idx.find("the").len(), 3);
    }
    #[test] fn empty_query() {
        let idx = SearchIndex::build("hello");
        assert!(idx.find("").is_empty());
    }
    #[test] fn line_number() {
        let idx = SearchIndex::build("line1\nline2\nline3");
        let m = idx.find("line3");
        assert_eq!(m[0].line, 3);
        assert_eq!(m[0].column, 1);
    }
    #[test] fn snippet_present() {
        let idx = SearchIndex::build("The quick brown fox jumps");
        let m = idx.find("fox");
        assert!(m[0].snippet.contains("fox"));
    }
    #[test] fn limited() {
        let idx = SearchIndex::build("a a a a a");
        assert_eq!(idx.find_limited("a", 2).len(), 2);
    }
}
