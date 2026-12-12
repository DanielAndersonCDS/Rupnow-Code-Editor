//! C++ tokenizer (the C tokenizer with C++ keywords and types).
pub fn token_at(b: &[u8], i: usize) -> Option<(usize, usize)> {
    super::c::tokenize(b, i, true, false)
}
