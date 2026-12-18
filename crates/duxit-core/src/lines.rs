//! Byte offset to 1-based line and column. Columns count characters
//! (Unicode scalar values), not bytes.

#[derive(Debug, Clone)]
pub struct LineIndex<'s> {
    src: &'s str,
    starts: Vec<usize>,
}

impl<'s> LineIndex<'s> {
    pub fn new(src: &'s str) -> Self {
        let mut starts = vec![0];
        starts.extend(src.match_indices('\n').map(|(i, _)| i + 1));
        Self { src, starts }
    }

    /// One-based UTF-16 column for an editor link, given the diagnostic line.
    pub fn editor_column(&self, line: usize, offset: usize) -> usize {
        self.src[self.starts[line - 1]..offset.min(self.src.len())]
            .encode_utf16()
            .count()
            + 1
    }

    /// 1-based `(line, column)` of a byte offset.
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.src.len());
        let line = self.starts.partition_point(|&s| s <= offset) - 1;
        let col = self.src[self.starts[line]..offset].chars().count() + 1;
        (line + 1, col)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_chars_not_bytes() {
        let src = "æø\n  🇩🇰x";
        let idx = super::LineIndex::new(src);
        assert_eq!(idx.line_col(0), (1, 1));
        assert_eq!(idx.line_col(2), (1, 2));
        assert_eq!(idx.line_col(src.find('x').unwrap()), (2, 5));
        assert_eq!(idx.line_col(src.len()), (2, 6));
        assert_eq!(idx.editor_column(2, src.find('x').unwrap()), 7);
    }
}
