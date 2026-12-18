pub const MAGIC: &[u8; 8] = b"G51JM01\0";
pub const IMAGE_BYTES: usize = 32;
pub const CONTENT_OFFSET: usize = MAGIC.len() + IMAGE_BYTES;
pub const JOURNAL_LEN: usize = CONTENT_OFFSET + 2 * 224;
