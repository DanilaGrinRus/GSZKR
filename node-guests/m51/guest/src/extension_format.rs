pub const MAGIC: &[u8; 8] = b"G51LM01\0";
pub const STATE_LEN: usize = 224;
pub const JOURNAL_LEN: usize = MAGIC.len() + 2 * STATE_LEN;

pub fn start(journal: &[u8; JOURNAL_LEN]) -> &[u8] {
    assert_eq!(&journal[..MAGIC.len()], MAGIC);
    &journal[MAGIC.len()..MAGIC.len() + STATE_LEN]
}

pub fn end(journal: &[u8; JOURNAL_LEN]) -> &[u8] {
    assert_eq!(&journal[..MAGIC.len()], MAGIC);
    &journal[MAGIC.len() + STATE_LEN..]
}

pub fn journal(from: &[u8], to: &[u8]) -> [u8; JOURNAL_LEN] {
    let mut output = [0; JOURNAL_LEN];
    output[..MAGIC.len()].copy_from_slice(MAGIC);
    output[MAGIC.len()..MAGIC.len() + STATE_LEN].copy_from_slice(from);
    output[MAGIC.len() + STATE_LEN..].copy_from_slice(to);
    output
}
