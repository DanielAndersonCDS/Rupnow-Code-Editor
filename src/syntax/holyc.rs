//! HolyC (TempleOS) tokenizer: C-like, with U0/I64/F64... types and its own keywords.
pub fn token_at(b: &[u8], i: usize) -> Option<(usize, usize)> {
    super::c::tokenize(b, i, false, true)
}
