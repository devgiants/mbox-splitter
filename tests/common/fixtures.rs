pub const PRIVATE: &[u8] = b"From private-token";

pub fn message(size: usize) -> Vec<u8> {
    assert!(size >= 6);
    let mut bytes = vec![b'x'; size];
    bytes[..5].copy_from_slice(b"From ");
    bytes[size - 1] = b'\n';
    bytes
}
